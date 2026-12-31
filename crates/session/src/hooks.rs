//! Per-pane, opt-in interactive startup wrappers. Never edit user dotfiles.
use alacritty_terminal::tty::{Options, Shell};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(super) struct Hooks(PathBuf);
impl Hooks {
    fn directory() -> io::Result<Self> {
        let mut bytes = [0; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let base = env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let path = base.join(format!("hioke-{:032x}", u128::from_ne_bytes(bytes)));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
    fn write(&self, file: &str, data: &str) -> io::Result<()> {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.0.join(file))?
            .write_all(data.as_bytes())
    }
    pub(super) fn setup(options: &mut Options, shell: &[String]) -> io::Result<Option<Self>> {
        let exe = match shell {
            [] => env::var("SHELL").unwrap_or_default(),
            [exe] => exe.clone(),
            _ => return Ok(None),
        };
        let name = Path::new(&exe).file_name().and_then(|s| s.to_str());
        if !matches!(name, Some("bash" | "zsh")) {
            return Ok(None);
        }
        let hooks = Self::directory()?;
        let path = hooks
            .0
            .to_str()
            .ok_or_else(|| io::Error::other("non-UTF8 runtime directory"))?;
        if name == Some("bash") {
            hooks.write(
                "bashrc",
                &[
                    if cfg!(target_os = "macos") {
                        include_str!("../../../shell/start-login.bash")
                    } else {
                        "if [[ -r ~/.bashrc ]]; then source ~/.bashrc; fi\n"
                    },
                    include_str!("../../../shell/hioke.bash"),
                ]
                .concat(),
            )?;
            options.shell = Some(Shell::new(
                exe,
                vec!["--rcfile".into(), format!("{path}/bashrc"), "-i".into()],
            ));
        } else {
            // Run the real .zshenv before .zshrc. Preserve any ZDOTDIR it sets.
            hooks.write(".zshenv", include_str!("../../../shell/start.zshenv"))?;
            hooks.write(".zprofile", include_str!("../../../shell/start.zprofile"))?;
            hooks.write(
                ".zshrc",
                concat!(
                    include_str!("../../../shell/start.zshrc"),
                    "\n",
                    include_str!("../../../shell/hioke.zsh")
                ),
            )?;
            let previous = env::var("ZDOTDIR").ok();
            options.env.insert(
                "HIOKE_DOTDIR_SET".into(),
                u8::from(previous.is_some()).to_string(),
            );
            options
                .env
                .insert("HIOKE_DOTDIR".into(), previous.unwrap_or_default());
            options.env.insert("ZDOTDIR".into(), path.into());
        }
        Ok(Some(hooks))
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for name in ["bashrc", ".zshenv", ".zprofile", ".zshrc"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_and_other_programs_are_untouched() {
        for cmd in [
            vec!["bash".into(), "-l".into()],
            vec!["sh".into()],
            vec!["nvim".into()],
        ] {
            let mut opts = Options::default();
            assert!(Hooks::setup(&mut opts, &cmd).unwrap().is_none());
            assert!(opts.env.is_empty() && opts.shell.is_none())
        }
    }
}

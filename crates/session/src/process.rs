//! Facts about a pane's processes, from /proc and pidfd on Linux and from
//! libproc and kqueue on macOS.
use alacritty_terminal::tty::Options;
use std::{os::fd::OwnedFd, path::PathBuf};

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    pub fn cwd(pid: u32) -> Option<PathBuf> {
        ember_macos::process::cwd(pid)
    }
    pub fn exit_watch(pid: u32) -> Option<OwnedFd> {
        ember_macos::process::exit_watch(pid).ok()
    }
    pub fn program(pid: u32) -> Option<String> {
        ember_macos::process::foreground(pid)
    }
    /// macOS terminals start login shells. Homebrew and others set PATH in
    /// profile files, and apps opened from Finder inherit only a minimal one.
    pub fn login_shell(exe: &str) -> bool {
        matches!(
            exe.rsplit('/').next(),
            Some("zsh" | "bash" | "fish" | "sh" | "ksh" | "tcsh" | "dash" | "nu")
        )
    }
    pub fn prepare(options: &mut Options) {
        let unset = |name| std::env::var_os(name).is_none_or(|v| v.is_empty());
        if ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().all(unset) {
            options.env.insert("LANG".into(), ember_macos::locale());
        }
        // Finder starts apps in the root directory.
        if options.working_directory.is_none()
            && std::env::current_dir().is_ok_and(|dir| dir.parent().is_none())
        {
            options.working_directory = std::env::var_os("HOME").map(PathBuf::from);
        }
    }
}
#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;
    use rustix::process::{Pid, PidfdFlags, pidfd_open};
    pub fn cwd(pid: u32) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }
    pub fn exit_watch(pid: u32) -> Option<OwnedFd> {
        Pid::from_raw(pid as _).and_then(|id| pidfd_open(id, PidfdFlags::empty()).ok())
    }
    fn group(stat: &str) -> Option<u32> {
        stat.rsplit_once(')')?
            .1
            .split_whitespace()
            .nth(5)?
            .parse::<u32>()
            .ok()
            .filter(|n| *n != 0)
    }
    pub fn program(pid: u32) -> Option<String> {
        let fg = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| group(&s))
            .unwrap_or(pid);
        std::fs::read_to_string(format!("/proc/{fg}/comm")).ok()
    }
    pub fn login_shell(_: &str) -> bool {
        false
    }
    pub fn prepare(_: &mut Options) {}
    #[cfg(test)]
    #[test]
    fn parses_proc_stat_with_unusual_names() {
        assert_eq!(group("120 (a job) here) S 1 11 22 33 1324 0"), Some(1324));
        assert_eq!(group("12 (cmd) S 1 11 22 33 -1 0"), None);
    }
}
pub(crate) use system::{cwd, exit_watch, login_shell, prepare};

/// The foreground program of the shell started as `pid`. Never reads command
/// arguments.
pub fn foreground(pid: u32) -> String {
    system::program(pid)
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

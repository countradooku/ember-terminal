//! Optional local Kitty transports. Treat even a local PTY as untrusted.
//! Paths are resolved below a configured directory. Inspect a file before
//! reading its data. Never print a path or OS error in a PTY reply.
use super::*;
use rustix::fs::{self, AtFlags, CWD, Mode, OFlags};
use std::os::{fd::OwnedFd, unix::ffi::OsStrExt};
use std::{
    ffi::OsStr,
    fs::File,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
};
#[cfg(target_os = "macos")]
#[path = "local/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "local/linux.rs"]
mod system;

pub(super) const ERROR: &str = "EBADF:Failed to read image file";

#[derive(Default, Debug)]
pub(super) struct Local {
    pub temporary: bool,
    pub directory: PathBuf,
}

fn disposable(name: &[u8], shared: bool) -> bool {
    let Some(suffix) = (if shared {
        name.strip_prefix(b"icat-")
            .or_else(|| name.strip_prefix(b"kitty-tty-graphics-protocol-"))
            .or_else(|| name.strip_prefix(b"tty-graphics-protocol-"))
    } else {
        name.strip_prefix(b"kitty-tty-graphics-protocol-")
            .or_else(|| name.strip_prefix(b"tty-graphics-protocol-"))
    }) else {
        return false;
    };
    !suffix.is_empty()
        && name.len() <= 255
        && suffix
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
}

impl Local {
    pub fn allows(&self, medium: u8) -> bool {
        match medium {
            b's' | b't' => self.temporary,
            b'f' => !self.directory.as_os_str().is_empty(),
            _ => false,
        }
    }

    fn location<'a>(&'a self, medium: u8, raw: &'a [u8]) -> Result<(&'a Path, &'a Path)> {
        ensure!(
            self.allows(medium) && !raw.is_empty() && raw.len() <= 4096,
            "disabled"
        );
        let path = Path::new(OsStr::from_bytes(raw));
        if medium == b'f' {
            let relative = path.strip_prefix(&self.directory)?;
            ensure!(
                relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
                "path"
            );
            return Ok((&self.directory, relative));
        }
        let shm = Path::new("/dev/shm");
        let (root, name) = if medium == b's' {
            (shm, raw.strip_prefix(b"/").unwrap_or(raw))
        } else {
            let parent = path.parent().ok_or_else(|| anyhow::anyhow!("parent"))?;
            ensure!(
                parent == Path::new("/tmp")
                    || cfg!(target_os = "macos") && parent == Path::new("/private/tmp")
                    || parent == shm
                    || parent.is_absolute() && parent == std::env::temp_dir(),
                "temporary directory"
            );
            (
                parent,
                path.file_name()
                    .ok_or_else(|| anyhow::anyhow!("filename"))?
                    .as_bytes(),
            )
        };
        ensure!(disposable(name, medium == b's'), "transfer name");
        Ok((root, Path::new(OsStr::from_bytes(name))))
    }

    fn open(&self, medium: u8, raw: &[u8]) -> Result<Source> {
        let (root, relative) = self.location(medium, raw)?;
        #[cfg(target_os = "macos")]
        if medium == b's' {
            return Ok(Source::Memory(hioke_macos::shm::Segment::open_private(
                relative.as_os_str().as_bytes(),
            )?));
        }
        let temporary = medium != b'f';
        let (dir, file) = system::open(root, relative, temporary)?;
        let info = fs::fstat(&file)?;
        ensure!(
            fs::FileType::from_raw_mode(info.st_mode) == fs::FileType::RegularFile
                && info.st_nlink == 1,
            "regular file"
        );
        if temporary {
            ensure!(
                info.st_uid == rustix::process::geteuid().as_raw() && info.st_mode & 0o077 == 0,
                "private"
            );
        }
        Ok(Source::File {
            dir,
            name: relative.to_owned(),
            file,
            info,
        })
    }

    pub fn decode(&self, p: &Params, upload: &mut Upload) -> Result<Arc<Image>> {
        let raw = std::mem::take(&mut upload.data);
        let source = self.open(p.medium, &raw)?;
        let temp = p.medium != b'f';
        let offset = u64::from(p.offset);
        let mut remaining = source
            .len()?
            .checked_sub(offset)
            .ok_or_else(|| anyhow::anyhow!("offset"))?;
        if source.padded() && !p.zip && p.format != 100 {
            // Raw pixels must fill the image exactly. Leave out the padding.
            let pixels = u64::from(p.w) * u64::from(p.h) * u64::from(p.format / 8);
            remaining = remaining.min(pixels)
        }
        // kitten icat 0.48.2 sets S to the encoded name's original length
        // for its 1x1 RGB transport probes. Never relax sizes on real uploads.
        let probe = p.action == b'q'
            && temp
            && p.size as usize == raw.len()
            && p.w == 1
            && p.h == 1
            && p.format == 24
            && remaining == 3;
        let size = if p.size == 0 || probe {
            remaining
        } else {
            u64::from(p.size)
        };
        ensure!(
            size > 0 && size <= remaining && size <= MAX_DATA as u64,
            "range"
        );
        ensure!(upload.charge(size as usize), "upload limit");
        upload.data.try_reserve_exact(size as usize)?;
        upload.data.resize(size as usize, 0);
        source.read(offset, &mut upload.data)?;
        let image = p.decode(std::mem::take(&mut upload.data))?;
        if temp {
            source.remove()?;
        }
        Ok(image)
    }
}

enum Source {
    File {
        dir: OwnedFd,
        name: PathBuf,
        file: OwnedFd,
        info: fs::Stat,
    },
    #[cfg(target_os = "macos")]
    Memory(hioke_macos::shm::Segment),
}
impl Source {
    fn len(&self) -> Result<u64> {
        Ok(match self {
            Self::File { info, .. } => u64::try_from(info.st_size)?,
            #[cfg(target_os = "macos")]
            Self::Memory(segment) => segment.len(),
        })
    }
    /// The reported length can include bytes the sender never wrote.
    fn padded(&self) -> bool {
        !matches!(self, Self::File { .. })
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> Result<()> {
        match self {
            Self::File { file, .. } => {
                let file: File = system::readable(file)?;
                file.read_exact_at(out, offset)?
            }
            #[cfg(target_os = "macos")]
            Self::Memory(segment) => segment.read(offset, out)?,
        }
        Ok(())
    }
    fn remove(self) -> Result<()> {
        match self {
            Self::File {
                dir, name, info, ..
            } => {
                let current = fs::statat(&dir, &name, AtFlags::SYMLINK_NOFOLLOW)?;
                ensure!(
                    current.st_dev == info.st_dev
                        && current.st_ino == info.st_ino
                        && current.st_nlink == 1,
                    "changed"
                );
                fs::unlinkat(&dir, &name, AtFlags::empty())?;
            }
            #[cfg(target_os = "macos")]
            Self::Memory(segment) => segment.unlink()?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn params(medium: u8) -> Params {
        Params {
            action: b'T',
            medium,
            format: 24,
            w: 1,
            h: 1,
            ..Default::default()
        }
    }
    fn load(local: &Local, p: &Params, path: &Path) -> Result<Vec<u8>> {
        let mut upload = Upload::default();
        upload.data = path.as_os_str().as_bytes().to_vec();
        local.decode(p, &mut upload).map(|i| i.rgba.to_vec())
    }
    fn unique(prefix: &str) -> String {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("{prefix}{}-{n}", std::process::id())
    }

    #[test]
    fn image_folder_stays_confined() {
        let base = std::env::temp_dir().canonicalize().unwrap();
        let root = base.join(unique("hioke-images-"));
        let outside = base.join(unique("hioke-outside-"));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(&outside, [1, 2, 3]).unwrap();
        std::fs::write(root.join("a.rgb"), [9, 7, 8, 5, 4]).unwrap();
        symlink("a.rgb", root.join("inside")).unwrap();
        symlink(&outside, root.join("escape")).unwrap();
        let local = Local {
            temporary: false,
            directory: root.clone(),
        };
        let p = Params {
            offset: 1,
            size: 3,
            ..params(b'f')
        };
        assert_eq!(
            load(&local, &p, &root.join("a.rgb")).unwrap(),
            [7, 8, 5, 255]
        );
        assert_eq!(
            load(&local, &p, &root.join("inside")).unwrap(),
            [7, 8, 5, 255]
        );
        assert!(root.join("a.rgb").exists());
        for bad in [
            root.join("escape"),
            root.join("../").join(outside.file_name().unwrap()),
            outside.clone(),
            root.clone(),
            root.join("missing"),
        ] {
            assert!(load(&local, &p, &bad).is_err(), "{bad:?}");
        }
        std::fs::hard_link(root.join("a.rgb"), root.join("b.rgb")).unwrap();
        assert!(load(&local, &p, &root.join("a.rgb")).is_err());
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_file(outside).unwrap();
    }

    #[test]
    fn temporary_files_are_private_and_removed() {
        let on = Local {
            temporary: true,
            ..Default::default()
        };
        for dir in [std::env::temp_dir(), "/tmp".into()] {
            let path = dir.join(unique("tty-graphics-protocol-"));
            std::fs::write(&path, [1, 2, 3]).unwrap();
            let mode = |m| std::fs::set_permissions(&path, PermissionsExt::from_mode(m)).unwrap();
            mode(0o644);
            assert!(load(&on, &params(b't'), &path).is_err());
            mode(0o600);
            assert!(load(&Local::default(), &params(b't'), &path).is_err());
            assert!(path.exists());
            assert_eq!(load(&on, &params(b't'), &path).unwrap(), [1, 2, 3, 255]);
            assert!(!path.exists());
        }
        let link = std::env::temp_dir().join(unique("tty-graphics-protocol-"));
        symlink("/etc/hosts", &link).unwrap();
        assert!(load(&on, &params(b't'), &link).is_err());
        std::fs::remove_file(link).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shared_memory_ignores_page_padding() {
        let on = Local {
            temporary: true,
            ..Default::default()
        };
        let name = unique("icat-");
        hioke_macos::shm::create(&name, &[4, 5, 6], 0o600).unwrap();
        let path = PathBuf::from(format!("/{name}"));
        // The probe of `kitten icat` reports the length of its encoded name.
        let probe = Params {
            action: b'q',
            size: path.as_os_str().len() as u32,
            ..params(b's')
        };
        assert_eq!(load(&on, &probe, &path).unwrap(), [4, 5, 6, 255]);
        assert!(load(&on, &params(b's'), &path).is_err());
    }
}

//! Optional Linux Kitty transports. Treat even a local PTY as untrusted.
//! Paths are resolved below a configured directory. Inspect O_PATH descriptors
//! before reopening for data. Never print a path or OS error in a PTY reply.
use super::*;
use rustix::fs::{self, AtFlags, CWD, Mode, OFlags, ResolveFlags};
use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
use std::{
    ffi::OsStr,
    fs::File,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
};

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

    pub fn decode(&self, p: &Params, upload: &mut Upload) -> Result<Arc<Image>> {
        let raw = std::mem::take(&mut upload.data);
        let (root, relative) = self.location(p.medium, &raw)?;
        let temp = p.medium != b'f';
        let path_flags = OFlags::PATH | OFlags::CLOEXEC;
        let dir = fs::openat2(
            CWD,
            root,
            path_flags | OFlags::DIRECTORY,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS,
        )?;
        let mut resolve =
            ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV;
        if temp {
            resolve |= ResolveFlags::NO_SYMLINKS
        }
        let pinned = fs::openat2(&dir, relative, path_flags, Mode::empty(), resolve)?;
        let info = fs::fstat(&pinned)?;
        ensure!(
            fs::FileType::from_raw_mode(info.st_mode) == fs::FileType::RegularFile
                && info.st_nlink == 1,
            "regular file"
        );
        if temp {
            ensure!(
                info.st_uid == rustix::process::geteuid().as_raw() && info.st_mode & 0o077 == 0,
                "private"
            );
        }
        let offset = u64::from(p.offset);
        let remaining = u64::try_from(info.st_size)?
            .checked_sub(offset)
            .ok_or_else(|| anyhow::anyhow!("offset"))?;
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
        let source = File::open(format!("/proc/self/fd/{}", pinned.as_raw_fd()))?;
        ensure!(upload.charge(size as usize), "upload limit");
        upload.data.try_reserve_exact(size as usize)?;
        upload.data.resize(size as usize, 0);
        source.read_exact_at(&mut upload.data, offset)?;
        let image = p.decode(std::mem::take(&mut upload.data))?;
        if temp {
            let current = fs::statat(&dir, relative, AtFlags::SYMLINK_NOFOLLOW)?;
            ensure!(
                current.st_dev == info.st_dev
                    && current.st_ino == info.st_ino
                    && current.st_nlink == 1,
                "changed"
            );
            fs::unlinkat(&dir, relative, AtFlags::empty())?;
        }
        Ok(image)
    }
}

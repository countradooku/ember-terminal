use super::*;
use rustix::fs::ResolveFlags;
use std::os::fd::AsRawFd;

/// Pin a file with O_PATH, so nothing is opened for reading before its type
/// and owner have been checked.
pub(super) fn open(root: &Path, name: &Path, temporary: bool) -> Result<(OwnedFd, OwnedFd)> {
    let flags = OFlags::PATH | OFlags::CLOEXEC;
    let dir = fs::openat2(
        CWD,
        root,
        flags | OFlags::DIRECTORY,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?;
    let mut resolve = ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV;
    if temporary {
        resolve |= ResolveFlags::NO_SYMLINKS
    }
    let file = fs::openat2(&dir, name, flags, Mode::empty(), resolve)?;
    Ok((dir, file))
}
pub(super) fn readable(pinned: &OwnedFd) -> Result<File> {
    Ok(File::open(format!("/proc/self/fd/{}", pinned.as_raw_fd()))?)
}

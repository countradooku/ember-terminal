//! POSIX shared memory. macOS has no /dev/shm, and its segments can be mapped
//! but not read like files.
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

pub struct Segment {
    name: CString,
    fd: OwnedFd,
    len: u64,
}
impl Segment {
    /// Open a segment that belongs to this user and that nobody else can use.
    pub fn open_private(name: &[u8]) -> io::Result<Self> {
        let mut path = vec![b'/'];
        path.extend(name);
        let name = CString::new(path)?;
        // SAFETY: the name is a valid C string and the result is checked.
        let fd = unsafe {
            let fd = libc::shm_open(name.as_ptr(), libc::O_RDONLY, 0);
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            OwnedFd::from_raw_fd(fd)
        };
        // SAFETY: fstat fills the record it is given or fails.
        let stat = unsafe {
            let mut stat = std::mem::zeroed::<libc::stat>();
            if libc::fstat(fd.as_raw_fd(), &mut stat) != 0 {
                return Err(io::Error::last_os_error());
            }
            stat
        };
        // SAFETY: geteuid always succeeds.
        if stat.st_uid != unsafe { libc::geteuid() } || stat.st_mode & 0o077 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(Self {
            name,
            fd,
            len: stat.st_size.try_into().unwrap_or(0),
        })
    }
    /// The size in bytes, which macOS rounds up to whole memory pages.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> u64 {
        self.len
    }
    pub fn read(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        let end = offset
            .checked_add(out.len() as u64)
            .filter(|end| *end <= self.len && !out.is_empty())
            .ok_or(io::ErrorKind::UnexpectedEof)? as usize;
        // SAFETY: the range was checked against the segment's size, which
        // macOS allows to be set only once, so the mapping can't shrink.
        unsafe {
            let map = libc::mmap(
                std::ptr::null_mut(),
                end,
                libc::PROT_READ,
                libc::MAP_SHARED,
                self.fd.as_raw_fd(),
                0,
            );
            if map == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            std::ptr::copy_nonoverlapping(
                map.cast::<u8>().add(offset as usize),
                out.as_mut_ptr(),
                out.len(),
            );
            libc::munmap(map, end);
        }
        Ok(())
    }
    pub fn unlink(self) -> io::Result<()> {
        // SAFETY: the name is a valid C string.
        if unsafe { libc::shm_unlink(self.name.as_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Create a segment holding `data`, for tests of the transfer protocol.
#[doc(hidden)]
pub fn create(name: &str, data: &[u8], mode: libc::mode_t) -> io::Result<()> {
    let name = CString::new(format!("/{name}"))?;
    // SAFETY: every call's result is checked and the mapping covers `data`.
    unsafe {
        let fd = libc::shm_open(
            name.as_ptr(),
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
            libc::c_uint::from(mode),
        );
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        if libc::ftruncate(fd.as_raw_fd(), data.len() as _) != 0 {
            return Err(io::Error::last_os_error());
        }
        let map = libc::mmap(
            std::ptr::null_mut(),
            data.len(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd.as_raw_fd(),
            0,
        );
        if map == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), map.cast(), data.len());
        libc::munmap(map, data.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_segments_only() {
        let name = format!("ember-shm-{}", std::process::id());
        create(&name, b"pixels", 0o600).unwrap();
        let segment = Segment::open_private(name.as_bytes()).unwrap();
        let mut out = [0; 4];
        segment.read(2, &mut out).unwrap();
        assert_eq!(&out, b"xels");
        assert!(segment.read(segment.len(), &mut out).is_err());
        assert!(segment.read(u64::MAX, &mut out).is_err());
        segment.unlink().unwrap();
        assert!(Segment::open_private(name.as_bytes()).is_err());
        create(&name, b"pixels", 0o644).unwrap();
        assert!(Segment::open_private(name.as_bytes()).is_err());
        let name = CString::new(format!("/{name}")).unwrap();
        unsafe { libc::shm_unlink(name.as_ptr()) };
    }
}

//! What Linux reads from /proc and pidfd: working directories, the foreground
//! program and child exits.
use std::{
    ffi::{CStr, OsStr},
    io,
    mem::MaybeUninit,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::Command,
};

fn info<T>(pid: u32, flavor: libc::c_int) -> Option<T> {
    let mut data = MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as libc::c_int;
    // SAFETY: the buffer is `size` bytes. Only a completely filled record is
    // read, and both record types used here are plain integers and arrays.
    unsafe {
        (libc::proc_pidinfo(pid as _, flavor, 0, data.as_mut_ptr().cast(), size) == size)
            .then(|| data.assume_init())
    }
}
fn directory(pid: u32) -> Option<PathBuf> {
    let info: libc::proc_vnodepathinfo = info(pid, libc::PROC_PIDVNODEPATHINFO)?;
    let path = info.pvi_cdir.vip_path.as_flattened();
    let bytes: Vec<u8> = path
        .iter()
        .map(|c| *c as u8)
        .take_while(|c| *c != 0)
        .collect();
    (!bytes.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(&bytes)))
}
fn children(pid: u32) -> Vec<u32> {
    let mut pids = [0i32; 64];
    // SAFETY: the length is the size of the array in bytes.
    unsafe {
        libc::proc_listchildpids(pid as _, pids.as_mut_ptr().cast(), size_of_val(&pids) as _);
    }
    pids.iter().filter(|p| **p > 0).map(|p| *p as u32).collect()
}
// The default shell is a child of the system's `login`, which belongs to root
// and hides its details. Explicit commands are the process itself.
fn shell(pid: u32) -> Option<(u32, PathBuf)> {
    directory(pid).map(|dir| (pid, dir)).or_else(|| {
        children(pid)
            .into_iter()
            .find_map(|child| directory(child).map(|dir| (child, dir)))
    })
}
/// The current directory of the shell started as `pid`.
pub fn cwd(pid: u32) -> Option<PathBuf> {
    shell(pid).map(|s| s.1)
}
/// The short name of the terminal's foreground program.
pub fn foreground(pid: u32) -> Option<String> {
    let shell = shell(pid)?.0;
    let info: libc::proc_bsdinfo = info(shell, libc::PROC_PIDTBSDINFO)?;
    // The leader of a pipeline can finish before the rest of its group.
    name(info.e_tpgid).or_else(|| name(shell))
}
fn name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let mut buf = [0u8; 256];
    // SAFETY: libproc writes at most the given number of bytes.
    let n = unsafe { libc::proc_name(pid as _, buf.as_mut_ptr().cast(), buf.len() as _) };
    if n <= 0 {
        return None;
    }
    CStr::from_bytes_until_nul(&buf)
        .ok()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
}

/// Start again from the real path when a link outside an app bundle leads to
/// the executable inside it. macOS finds the bundle, and with it the icon and
/// notifications, only through the path that was launched.
pub fn follow_bundle_link() {
    let Ok(launched) = std::env::current_exe() else {
        return;
    };
    if let Some(real) = bundled(&launched) {
        // Returns only on failure. Ember works without the bundle too.
        let _ = Command::new(real).args(std::env::args_os().skip(1)).exec();
    }
}
fn bundled(launched: &Path) -> Option<PathBuf> {
    let real = launched.canonicalize().ok()?;
    (launched.is_symlink() && real.parent()?.ends_with("Contents/MacOS")).then_some(real)
}

/// A descriptor that becomes readable when `pid` exits, like a Linux pidfd.
pub fn exit_watch(pid: u32) -> io::Result<OwnedFd> {
    // SAFETY: kqueue has no preconditions, and a valid result is owned here.
    let queue = unsafe {
        let fd = libc::kqueue();
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedFd::from_raw_fd(fd)
    };
    let change = libc::kevent {
        ident: pid as _,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    // SAFETY: one change is submitted and no events are returned. kqueue
    // descriptors aren't inherited by fork, so no close-on-exec flag is needed.
    let result = unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            &change,
            1,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        )
    };
    if result == 0 {
        return Ok(queue);
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        // Already gone. A socket whose peer has closed is always readable.
        return Ok(UnixStream::pair()?.0.into());
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(fd: &OwnedFd, timeout: i32) -> bool {
        let mut poll = libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe { libc::poll(&mut poll, 1, timeout) == 1 }
    }
    #[test]
    fn links_into_a_bundle() {
        let root = std::env::temp_dir().join(format!("ember-link-{}", std::process::id()));
        let dir = root.join("Test.app/Contents/MacOS");
        std::fs::create_dir_all(&dir).unwrap();
        let root = root.canonicalize().unwrap();
        let (real, link) = (root.join("Test.app/Contents/MacOS/test"), root.join("link"));
        std::fs::write(&real, "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(bundled(&link), Some(real.clone()));
        assert_eq!(bundled(&real), None);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn directory_and_exit_of_a_child() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .current_dir(&dir)
            .spawn()
            .unwrap();
        assert_eq!(cwd(child.id()), Some(dir));
        assert_eq!(name(child.id()).as_deref(), Some("sleep"));
        let watch = exit_watch(child.id()).unwrap();
        assert!(!ready(&watch, 0));
        child.kill().unwrap();
        assert!(ready(&watch, 5000));
        // Exited but not reaped, then gone.
        assert!(ready(&exit_watch(child.id()).unwrap(), 5000));
        child.wait().unwrap();
        assert!(ready(&exit_watch(child.id()).unwrap(), 0));
        assert_eq!(cwd(child.id()), None);
    }
}

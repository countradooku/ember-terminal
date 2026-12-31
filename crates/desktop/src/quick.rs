//! Single drop-down owner per display and application ID. Untrusted PTY output
//! never enters this channel. Only three fixed visibility requests are accepted.
use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Toggle,
    Show,
    Hide,
}
impl Visibility {
    fn byte(self) -> u8 {
        match self {
            Self::Toggle => 1,
            Self::Show => 2,
            Self::Hide => 3,
        }
    }
    fn parse(data: &[u8]) -> Option<Self> {
        match data {
            [1] => Some(Self::Toggle),
            [2] => Some(Self::Show),
            [3] => Some(Self::Hide),
            _ => None,
        }
    }
}

/// A private directory for sockets and locks. macOS gives each user one as
/// TMPDIR.
pub(crate) fn runtime_dir() -> Result<PathBuf> {
    if cfg!(target_os = "macos") {
        return Ok(std::env::temp_dir());
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .context("Quick terminal needs XDG_RUNTIME_DIR")
}
pub(crate) fn lock_file(path: &Path) -> std::io::Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
}

pub struct Owner {
    _lock: File,
    path: PathBuf,
    socket: UnixDatagram,
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
impl Owner {
    pub fn acquire(class: &str, request: Visibility, initial_only: bool) -> Result<Option<Self>> {
        let dir = runtime_dir()?;
        let mut key = DefaultHasher::new();
        std::env::var_os("WAYLAND_DISPLAY")
            .or_else(|| std::env::var_os("DISPLAY"))
            .hash(&mut key);
        class.hash(&mut key);
        Self::open(&dir, key.finish(), request, initial_only)
    }
    fn open(dir: &Path, key: u64, request: Visibility, initial_only: bool) -> Result<Option<Self>> {
        let meta = fs::symlink_metadata(dir)?;
        ensure!(
            dir.is_absolute()
                && meta.is_dir()
                && meta.mode() & 0o077 == 0
                && meta.uid() == rustix::process::geteuid().as_raw(),
            "Quick terminal requires a private runtime directory owned by this user"
        );
        let path = dir.join(format!("ember-quick-{key:x}.sock"));
        let lock = lock_file(&path.with_extension("lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::Error(err)) => return Err(err.into()),
            Err(TryLockError::WouldBlock) => {
                ensure!(
                    !initial_only,
                    "Quick terminal already running. A startup command or directory cannot be forwarded."
                );
                let socket = UnixDatagram::unbound()?;
                socket.set_write_timeout(Some(Duration::from_millis(250)))?;
                for n in 0..=20 {
                    match socket.send_to(&[request.byte()], &path) {
                        Ok(_) => return Ok(None),
                        Err(e)
                            if n < 20
                                && matches!(
                                    e.kind(),
                                    std::io::ErrorKind::NotFound
                                        | std::io::ErrorKind::ConnectionRefused
                                ) =>
                        {
                            std::thread::sleep(Duration::from_millis(10))
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
            }
        }
        if let Ok(meta) = fs::symlink_metadata(&path) {
            ensure!(
                meta.file_type().is_socket(),
                "Unexpected file at quick terminal socket path"
            );
            fs::remove_file(&path)?;
        }
        if request == Visibility::Hide {
            return Ok(None);
        }
        let socket = UnixDatagram::bind(&path)?;
        Ok(Some(Self {
            _lock: lock,
            path,
            socket,
        }))
    }
    pub fn listen(&self, send: impl Fn(Visibility) -> bool + Send + 'static) -> Result<()> {
        let socket = self.socket.try_clone()?;
        std::thread::Builder::new()
            .name("ember-quick".into())
            .spawn(move || {
                let mut data = [0u8; 2];
                loop {
                    match socket.recv(&mut data) {
                        Ok(n) => {
                            if let Some(action) = Visibility::parse(&data[..n])
                                && !send(action)
                            {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    #[test]
    fn one_owner_and_fixed_requests() {
        let dir = std::env::temp_dir().join(format!(
            // Socket paths are limited to about 100 bytes on macOS.
            "ember-{}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let open = |v, flag| Owner::open(&dir, 0, v, flag);
        use Visibility::*;
        assert!(open(Hide, false).unwrap().is_none());
        let owner = open(Show, false).unwrap().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        owner
            .listen(move |v| {
                tx.send(v).unwrap();
                false
            })
            .unwrap();
        assert!(open(Toggle, true).is_err());
        assert_eq!(Visibility::parse(&[1, 2]), None);
        assert!(open(Hide, false).unwrap().is_none());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Hide);
        drop(owner);
        drop(open(Toggle, false).unwrap().unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}

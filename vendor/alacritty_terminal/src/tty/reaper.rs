//! Hioke: asynchronously reap only children transferred from closed PTYs.
//! A single SIGCHLD receiver sleeps even if a detached job runs indefinitely.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::Child;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use signal_hook::consts::SIGCHLD;
use signal_hook::low_level::{pipe, unregister};

struct Reaper {
    pending: Arc<Mutex<Vec<Child>>>,
    wake: UnixStream,
}

impl Reaper {
    fn start() -> io::Result<Self> {
        let (mut reader, wake) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        let sig = pipe::register(SIGCHLD, wake.try_clone()?)?;
        let pending = Arc::new(Mutex::new(Vec::<Child>::new()));
        let children = pending.clone();
        let worker = thread::Builder::new()
            .name("hioke-reap".into())
            .spawn(move || {
                let mut buf = [0; 512];
                loop {
                    match reader.read(&mut buf) {
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Ok(0) | Err(_) => break,
                        Ok(_) => (),
                    }
                    children.lock().unwrap().retain_mut(|child| loop {
                        match child.try_wait() {
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                            result => break matches!(result, Ok(None)),
                        }
                    });
                }
            });
        if let Err(e) = worker {
            unregister(sig);
            return Err(e);
        }
        Ok(Self { pending, wake })
    }
}

pub(super) fn submit(mut child: Child) {
    static REAPER: OnceLock<Option<Reaper>> = OnceLock::new();
    let Some(reaper) = REAPER.get_or_init(|| Reaper::start().ok()) else {
        // Fall back to the original synchronous path under resource exhaustion.
        let _ = child.wait();
        return;
    };
    reaper.pending.lock().unwrap().push(child);
    // Also cover exit before registration or insertion. WouldBlock means a wake
    // is already queued. write_all retries interrupted writes.
    let _ = (&reaper.wake).write_all(&[1]);
}

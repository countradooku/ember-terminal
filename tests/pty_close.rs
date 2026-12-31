#![forbid(unsafe_code)]
use alacritty_terminal::event::WindowSize;
use alacritty_terminal::tty::{self, Options, Shell};
use std::io::{ErrorKind, Read};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn closing_the_master_unblocks_a_reader_ignoring_hangup() {
    // The shell cannot finish until the PTY master closes. Waiting inside
    // Pty::drop before releasing the master would deadlock this pair.
    let opts = Options {
        shell: Some(Shell::new(
            "/bin/sh".into(),
            vec!["-c".into(), "trap '' HUP; printf R; read -r line".into()],
        )),
        ..Options::default()
    };
    let size = WindowSize {
        num_lines: 24,
        num_cols: 80,
        cell_width: 8,
        cell_height: 16,
    };
    let pty = tty::new(&opts, size, 1).unwrap();
    let child = rustix::process::Pid::from_child(pty.child());
    let limit = Duration::from_secs(3);
    let start = Instant::now();
    loop {
        let mut b = [0];
        match pty.file().read(&mut b) {
            Ok(1) if b[0] == b'R' => break,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => (),
            other => panic!("missing child handshake: {other:?}"),
        }
        assert!(start.elapsed() < limit);
        thread::sleep(Duration::from_millis(10));
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        drop(pty);
        tx.send(()).unwrap();
    });
    rx.recv_timeout(limit)
        .expect("PTY worker blocked on child exit");
    let start = Instant::now();
    while rustix::process::test_kill_process(child).is_ok() {
        assert!(start.elapsed() < limit, "child was not reaped");
        thread::sleep(Duration::from_millis(10));
    }
}

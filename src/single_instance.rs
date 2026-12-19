//! Merge several launches into one window.
//!
//! Windows Explorer starts one process per selected file. The first process
//! takes a lock file and listens on a local socket; the others send their
//! paths to it and exit.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Name, Stream, prelude::*};

pub enum Role {
    /// Another instance has our files now; exit.
    Forwarded,
    /// We are the window. Paths sent by later launches arrive here.
    Primary(Receiver<PathBuf>),
}

fn user() -> String {
    let u = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    u.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn socket_name() -> std::io::Result<Name<'static>> {
    format!("picquick-{}.sock", user()).to_ns_name::<GenericNamespaced>()
}

pub fn claim_or_forward(files: &[PathBuf]) -> Role {
    let (tx, rx) = mpsc::channel();
    let lock_path = std::env::temp_dir().join(format!("picquick-{}.lock", user()));
    let Ok(lock) = OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path) else {
        return Role::Primary(rx); // can't coordinate; just run standalone
    };

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match lock.try_lock() {
            Ok(()) => {
                if let Err(e) = serve(lock, tx) {
                    eprintln!("picquick: single-instance listener failed: {e}");
                }
                return Role::Primary(rx);
            }
            Err(TryLockError::WouldBlock) => {
                if forward(files).is_ok() {
                    return Role::Forwarded;
                }
                // The primary may still be starting its listener.
                if Instant::now() > deadline {
                    return Role::Primary(rx);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(TryLockError::Error(_)) => return Role::Primary(rx),
        }
    }
}

fn forward(files: &[PathBuf]) -> std::io::Result<()> {
    let mut conn = Stream::connect(socket_name()?)?;
    let mut msg = String::new();
    for f in files {
        msg.push_str(&f.to_string_lossy());
        msg.push('\n');
    }
    msg.push('\n'); // blank line = end of list
    conn.write_all(msg.as_bytes())?;
    conn.flush()?;

    // Only exit once the window confirms it has the files; a window that is
    // closing won't answer, and we then open our own.
    let mut ack = String::new();
    BufReader::new(conn).read_line(&mut ack)?;
    if ack.trim() == "ok" {
        Ok(())
    } else {
        Err(std::io::Error::other("no acknowledgement"))
    }
}

fn serve(lock: File, tx: Sender<PathBuf>) -> std::io::Result<()> {
    // We hold the lock, so any existing socket file is stale.
    let listener = ListenerOptions::new().name(socket_name()?).try_overwrite(true).create_sync()?;
    std::thread::spawn(move || {
        let _lock = lock; // held for the life of the process
        for conn in listener.incoming().filter_map(Result::ok) {
            let mut reader = BufReader::new(conn);
            let mut paths = Vec::new();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let p = line.trim_end_matches(['\r', '\n']);
                if p.is_empty() {
                    break;
                }
                paths.push(PathBuf::from(p));
                line.clear();
            }
            if paths.into_iter().try_for_each(|p| tx.send(p)).is_err() {
                return; // window has closed; drop the connection unanswered
            }
            let _ = reader.get_mut().write_all(b"ok\n");
        }
    });
    Ok(())
}

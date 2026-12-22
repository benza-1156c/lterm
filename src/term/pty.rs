//! PTY session: spawns a shell and bridges it with the emulator.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use anyhow::{Context, Result};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::platform;

/// Callback used to wake the UI when new terminal output arrives.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Producer side of the PTY output channel.
///
/// The reader thread calls [`OutputSink::send`] which forwards the bytes and
/// wakes the UI thread so it can render them.
#[derive(Clone)]
pub struct OutputSink {
    tx: Sender<Vec<u8>>,
    wake: Waker,
}

impl OutputSink {
    pub fn new(wake: Waker) -> (Self, Receiver<Vec<u8>>) {
        let (tx, rx) = mpsc::channel();
        (Self { tx, wake }, rx)
    }

    fn send(&self, bytes: &[u8]) {
        if self.tx.send(bytes.to_vec()).is_ok() {
            (self.wake)();
        }
    }
}

/// A running shell attached to a pseudo terminal.
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    exited: Arc<AtomicBool>,
}

impl PtySession {
    /// Spawn `shell` inside a new PTY.
    ///
    /// Output is forwarded through `sink`; the returned [`Receiver`] is
    /// created with [`OutputSink::new`].
    pub fn spawn(
        shell: &str,
        cwd: Option<&Path>,
        cols: u16,
        rows: u16,
        sink: OutputSink,
    ) -> Result<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("failed to open a PTY")?;

        let mut command = CommandBuilder::new(shell);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "lterm");
        if let Some(cwd) = cwd
            && cwd.is_dir()
        {
            command.cwd(cwd);
        }

        let child = pair
            .slave
            .spawn_command(command)
            .with_context(|| format!("failed to spawn shell: {shell}"))?;
        drop(pair.slave);

        let mut reader = pair
            .master
            .try_clone_reader()
            .context("failed to clone PTY reader")?;
        let writer = pair
            .master
            .take_writer()
            .context("failed to take PTY writer")?;

        let exited = Arc::new(AtomicBool::new(false));
        let reader_exited = Arc::clone(&exited);
        thread::Builder::new()
            .name("lterm-pty-reader".into())
            .spawn(move || {
                let mut buffer = [0_u8; 8192];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => sink.send(&buffer[..n]),
                    }
                }
                reader_exited.store(true, Ordering::SeqCst);
                (sink.wake)();
            })
            .context("failed to spawn PTY reader thread")?;

        Ok(Self {
            master: pair.master,
            writer,
            child,
            exited,
        })
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.writer.write_all(bytes).context("PTY write failed")?;
        self.writer.flush().context("PTY flush failed")?;
        Ok(())
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.process_id()
    }

    /// Current working directory of the shell process, when the platform
    /// can report it.
    pub fn cwd(&self) -> Option<PathBuf> {
        platform::process_cwd(self.pid()?)
    }

    pub fn exited(&mut self) -> bool {
        if self.exited.load(Ordering::SeqCst) {
            return true;
        }
        matches!(self.child.try_wait(), Ok(Some(_)))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.kill();
    }
}

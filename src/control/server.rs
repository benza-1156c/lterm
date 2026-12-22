//! Control socket server running inside the GUI.
//!
//! Each connection carries exactly one request. The request is handed to the
//! UI thread (which owns the tabs) through a channel; the reply travels back
//! over a oneshot channel and out to the socket.

use std::sync::mpsc::{Receiver, SyncSender};

use super::{ControlRequest, ControlResponse};
use crate::term::Waker;

/// A request waiting to be executed by the UI thread.
pub struct Incoming {
    pub request: ControlRequest,
    pub reply: SyncSender<ControlResponse>,
}

/// Start listening on the control socket.
///
/// Returns `Ok(Some(receiver))` when this instance owns the socket,
/// `Ok(None)` when the platform has no control channel, and `Err` when
/// another instance already owns it or binding failed.
#[cfg(unix)]
pub fn spawn(waker: Waker) -> std::io::Result<Option<Receiver<Incoming>>> {
    use std::{
        fs,
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        thread,
    };

    let path = super::socket_path();
    let dir = path.parent().expect("socket path has a parent");
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;

    // If something answers, another lterm instance owns the control channel.
    if UnixStream::connect(&path).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "another lterm instance owns the control socket",
        ));
    }
    let _ = fs::remove_file(&path);

    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;

    let (tx, rx) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("lterm-control".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let inbox = tx.clone();
                let waker = waker.clone();
                let _ = thread::Builder::new()
                    .name("lterm-control-conn".into())
                    .spawn(move || {
                        let _ = handle_connection(stream, inbox, waker);
                    });
            }
        })?;

    Ok(Some(rx))
}

#[cfg(not(unix))]
pub fn spawn(_waker: Waker) -> std::io::Result<Option<Receiver<Incoming>>> {
    Ok(None)
}

#[cfg(unix)]
fn handle_connection(
    stream: std::os::unix::net::UnixStream,
    inbox: std::sync::mpsc::Sender<Incoming>,
    waker: Waker,
) -> std::io::Result<()> {
    use std::{
        io::{BufRead, BufReader, Write},
        time::Duration,
    };

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;

    let mut line = String::new();
    reader.read_line(&mut line)?;

    let response = match serde_json::from_str::<ControlRequest>(&line) {
        Ok(request) => {
            let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
            if inbox
                .send(Incoming {
                    request,
                    reply: reply_tx,
                })
                .is_err()
            {
                ControlResponse::error("lterm is shutting down")
            } else {
                (waker)();
                reply_rx
                    .recv_timeout(Duration::from_secs(15))
                    .unwrap_or_else(|_| ControlResponse::error("lterm did not respond in time"))
            }
        }
        Err(err) => ControlResponse::error(format!("invalid request: {err}")),
    };

    let mut payload = serde_json::to_string(&response).map_err(std::io::Error::other)?;
    payload.push('\n');
    writer.write_all(payload.as_bytes())
}

//! `dictate serve`: owns the model and the Wayland connection, and answers
//! requests from the client commands on the socket.

use std::fs;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::dictation::Dictation;
use crate::log;
use crate::socket::{self, Reply, Request};

/// How long a client may take to send its request. Requests are handled one at
/// a time, so a client that connects and stays silent would block the server.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Loads the model, then serves requests until interrupted. Interrupting while
/// recording discards the recording.
pub fn run(model_path: &Path) -> Result<()> {
    let mut dictation = Dictation::new(model_path)?;
    serve(|request| dictation.handle(request))
}

/// Binds the socket and answers each request with `dispatch`. A failing
/// dispatch is sent back as `Reply::Error`. Runs until interrupted.
fn serve(mut dispatch: impl FnMut(Request) -> Result<()>) -> Result<()> {
    let socket_path = socket::path()?;
    let listener = bind(&socket_path)?;
    ctrlc::set_handler({
        let socket_path = socket_path.clone();
        move || {
            let _ = fs::remove_file(&socket_path);
            process::exit(0);
        }
    })?;

    log::info!("Listening on {}", socket_path.display());
    // Failed connections are logged and do not stop the loop.
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                if let Err(err) = answer(&stream, &mut dispatch) {
                    log::warning!("Request failed: {err:#}");
                }
            }
            Err(err) => log::err!("Accept failed: {err}"),
        }
    }
    Ok(())
}

/// Reads one request from `stream`, dispatches it, and writes the reply.
fn answer(stream: &UnixStream, dispatch: impl FnOnce(Request) -> Result<()>) -> Result<()> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    // A connection with no request is a liveness probe from `bind`; nothing to answer.
    let Some(request) = socket::read_message(stream)? else {
        return Ok(());
    };
    let reply = match dispatch(request) {
        Ok(()) => Reply::Ok,
        Err(err) => Reply::Error(format!("{err:#}")),
    };
    socket::write_message(stream, &reply)
}

/// Binds `path`, refusing if a live server owns it and replacing a stale socket file.
fn bind(path: &Path) -> Result<UnixListener> {
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            bail!("{}: server already running", path.display());
        }
        fs::remove_file(path).with_context(|| format!("cannot remove {}", path.display()))?;
    }
    UnixListener::bind(path).with_context(|| format!("cannot bind {}", path.display()))
}

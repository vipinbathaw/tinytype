//! Tiny local control channel used by the CLI to talk to the running daemon.
//! Unix: a 0600 Unix-domain socket in the data/runtime dir. Windows: loopback
//! TCP on a fixed local port. Protocol: one request line, one `ok`/`err` reply.

#[cfg(unix)]
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender, SyncSender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

#[cfg(windows)]
use std::net::{TcpListener as Listener, TcpStream as Stream};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

#[cfg(windows)]
const WINDOWS_ADDR: &str = "127.0.0.1:47823";

#[derive(Clone, Debug)]
pub enum Request {
    Toggle,
    Cancel,
    LanguageShow,
    LanguageNext,
    LanguageSet(String),
    Status,
    Quit,
}

#[derive(Debug)]
pub struct IpcJob {
    pub request: Request,
    pub reply: SyncSender<String>,
}

pub type IpcSender = Sender<IpcJob>;

/// Parse one request line from a CLI client.
pub fn parse_request(line: &str) -> std::result::Result<Request, String> {
    let line = line.trim();
    if line.is_empty() {
        return Err("empty request".into());
    }
    let lower = line.to_ascii_lowercase();
    if lower == "toggle" {
        return Ok(Request::Toggle);
    }
    if lower == "cancel" {
        return Ok(Request::Cancel);
    }
    if lower == "status" {
        return Ok(Request::Status);
    }
    if lower == "quit" || lower == "shutdown" {
        return Ok(Request::Quit);
    }
    if lower == "language" || lower == "language show" || lower == "lang" || lower == "lang show" {
        return Ok(Request::LanguageShow);
    }
    if lower == "language next" || lower == "lang next" {
        return Ok(Request::LanguageNext);
    }
    if lower == "language set" || lower == "lang set" {
        return Err("missing language code after `set`".into());
    }
    for prefix in ["language set ", "lang set ", "language ", "lang "] {
        if lower.starts_with(prefix) {
            let arg = line[prefix.len()..].trim();
            if !arg.is_empty() {
                return Ok(Request::LanguageSet(arg.to_string()));
            }
        }
    }
    Err(format!("unknown request `{line}`"))
}

pub fn ok(body: &str) -> String {
    let body = body.trim_end_matches('\n');
    if body.is_empty() {
        "ok\n".into()
    } else {
        format!("ok\n{body}\n")
    }
}

pub fn err(body: &str) -> String {
    let body = body.trim_end_matches('\n');
    if body.is_empty() {
        "err\n".into()
    } else {
        format!("err\n{body}\n")
    }
}

fn unwrap_reply(reply: &str) -> std::result::Result<String, String> {
    let mut lines = reply.splitn(2, '\n');
    match lines.next().unwrap_or("") {
        "ok" => Ok(lines
            .next()
            .unwrap_or("")
            .trim_end_matches('\n')
            .to_string()),
        "err" => Err(lines
            .next()
            .unwrap_or("")
            .trim_end_matches('\n')
            .to_string()),
        _ => Err(format!("malformed daemon reply: {reply:?}")),
    }
}

pub struct Server {
    #[cfg(unix)]
    socket: PathBuf,
}

#[cfg(unix)]
impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

pub fn start_server(tx: IpcSender, socket: &Path) -> Result<Server> {
    #[cfg(unix)]
    let listener = {
        if socket.exists() {
            if Stream::connect(socket).is_ok() {
                bail!(
                    "another tinytype daemon is already running (socket {})",
                    socket.display()
                );
            }
            let _ = fs::remove_file(socket);
        }
        if let Some(parent) = socket.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create socket dir {}", parent.display()))?;
        }
        let listener = Listener::bind(socket).with_context(|| {
            format!(
                "bind control socket {} (set XDG_RUNTIME_DIR to a short directory if the path is too long)",
                socket.display()
            )
        })?;
        let _ = fs::set_permissions(socket, fs::Permissions::from_mode(0o600));
        listener
    };

    #[cfg(windows)]
    let listener = {
        let _ = socket;
        Listener::bind(WINDOWS_ADDR).with_context(|| format!("bind control port {WINDOWS_ADDR}"))?
    };

    thread::Builder::new()
        .name("tinytype-ipc".into())
        .spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        let tx = tx.clone();
                        let _ = thread::Builder::new()
                            .name("tinytype-ipc-client".into())
                            .spawn(move || handle_client(stream, tx));
                    }
                    Err(e) => eprintln!("control socket accept error: {e}"),
                }
            }
        })
        .context("spawn control socket thread")?;

    Ok(Server {
        #[cfg(unix)]
        socket: socket.to_path_buf(),
    })
}

fn handle_client(mut stream: Stream, tx: IpcSender) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(_) => return,
    };
    let mut line = String::new();
    let reply = match reader.read_line(&mut line) {
        Ok(0) => err("empty request"),
        Ok(_) => match parse_request(&line) {
            Ok(request) => {
                let (reply_tx, reply_rx) = mpsc::sync_channel(1);
                if tx
                    .send(IpcJob {
                        request,
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    err("daemon is shutting down")
                } else {
                    match reply_rx.recv_timeout(Duration::from_secs(300)) {
                        Ok(reply) => reply,
                        Err(_) => err("daemon did not answer in time"),
                    }
                }
            }
            Err(e) => err(&e),
        },
        Err(e) => err(&format!("could not read request: {e}")),
    };
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.flush();
}

/// Send one request to the running daemon and wait for its reply.
pub fn send_request(request: &str, socket: &Path) -> Result<String> {
    #[cfg(unix)]
    let mut stream = Stream::connect(socket).map_err(|e| {
        anyhow::anyhow!(
            "tinytype daemon is not running (could not connect to {}: {e})\nstart it with: tinytype daemon",
            socket.display()
        )
    })?;

    #[cfg(windows)]
    let mut stream = {
        let _ = socket;
        Stream::connect(WINDOWS_ADDR).map_err(|e| {
            anyhow::anyhow!(
                "tinytype daemon is not running (could not connect to {WINDOWS_ADDR}: {e})\nstart it with: tinytype daemon"
            )
        })?
    };

    stream.set_read_timeout(Some(Duration::from_secs(300)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    writeln!(stream, "{}", request.trim())?;
    stream.flush()?;

    let mut reply = String::new();
    stream
        .read_to_string(&mut reply)
        .context("read daemon reply")?;
    match unwrap_reply(&reply) {
        Ok(body) => Ok(body),
        Err(e) => bail!(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_requests() {
        assert!(matches!(parse_request("toggle").unwrap(), Request::Toggle));
        assert!(matches!(
            parse_request(" language next ").unwrap(),
            Request::LanguageNext
        ));
        match parse_request("language set hi").unwrap() {
            Request::LanguageSet(code) => assert_eq!(code, "hi"),
            _ => panic!("wrong request"),
        }
        assert!(matches!(
            parse_request("language").unwrap(),
            Request::LanguageShow
        ));
        assert!(parse_request("nonsense").is_err());
        assert!(parse_request("language set ").is_err());
    }

    #[test]
    fn wraps_and_unwraps_replies() {
        assert_eq!(unwrap_reply(&ok("hello\n")), Ok("hello".into()));
        assert_eq!(unwrap_reply(&err("boom\n")), Err("boom".into()));
        assert_eq!(unwrap_reply(&ok("")), Ok("".into()));
    }
}

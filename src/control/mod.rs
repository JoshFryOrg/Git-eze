//! The local control channel between the command line and the running app (CLI plan D3). No
//! network at all: a per-user named pipe on Windows (its DACL grants only the current user's SID,
//! remote clients refused, the first instance claimed so nobody can squat the name), a Unix
//! domain socket elsewhere (a 0700 folder, a 0600 socket, the peer's uid checked). Every request
//! carries a token written at start to `control.json` in the data folder, rotated every start.
//!
//! Requests are a closed enum ([`Request`]): only what the app's own menus do (open, focus, move
//! and close windows and tabs, read the command log). There is no "run a command" request and no
//! destructive one. No UI kit here: the app's glue is `ui::remote`.

pub mod client;
pub mod endpoint;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version; a mismatch is answered with the server's, and the CLI says to restart.
pub const PROTOCOL: u32 = 1;

/// What the running app writes to `control.json` so the command line can find it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub pid: u32,
    pub endpoint: String,
    pub protocol: u32,
    /// 32 random bytes, hex.
    pub token: String,
}

/// `control.json` in the data folder.
pub fn info_file(data_dir: &Path) -> PathBuf {
    data_dir.join("control.json")
}

pub fn read_info(data_dir: &Path) -> Option<Info> {
    serde_json::from_str(&std::fs::read_to_string(info_file(data_dir)).ok()?).ok()
}

/// Writes `control.json` readable only by the user (write then rename, mode 0600 on Unix).
pub fn write_info(data_dir: &Path, info: &Info) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let file = info_file(data_dir);
    let tmp = file.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(serde_json::to_string_pretty(info)?.as_bytes())?;
    }
    std::fs::rename(&tmp, &file)
}

/// A new token: 32 bytes from the OS's random source, as hex.
pub fn new_token() -> std::io::Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// One request: the closed list of what the channel can do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "args", rename_all = "kebab-case")]
pub enum Request {
    /// Is the app there, and which version.
    Ping,
    WindowList,
    /// A new window, with a tab for `path` when given.
    WindowNew {
        path: Option<PathBuf>,
    },
    WindowFocus {
        id: u64,
    },
    TabList,
    /// A tab for the repository at `path` in window `window` (else the first window, else a new
    /// one). A repository already open in a tab is brought forward instead.
    TabOpen {
        path: PathBuf,
        window: Option<u64>,
    },
    TabFocus {
        id: u64,
    },
    /// Closes a tab (the app asks first when its editor has unsaved edits).
    TabClose {
        id: u64,
    },
    /// Moves a tab to another window, or to a new one when `window` is `None`.
    TabMove {
        id: u64,
        window: Option<u64>,
    },
    /// The commands every tab has run this session, oldest first.
    LogCommands,
    /// A workspace's repositories, each in a tab of one window (the first window, else a new
    /// one); a repository already open in a tab stays where it is (N3e).
    WorkspaceOpen {
        paths: Vec<PathBuf>,
    },
}

/// A request on the wire: `{"v":1,"token":"...","id":1,"cmd":"tab-open","args":{...}}`.
#[derive(Serialize, Deserialize)]
pub struct Wire {
    pub v: u32,
    pub token: String,
    pub id: u64,
    #[serde(flatten)]
    pub request: Request,
}

/// The answer: `{"id":1,"ok":true,"data":{...}}` or `{"id":1,"ok":false,"error":{...}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Refusal>,
    /// The server's protocol version.
    pub v: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// `bad_token`, `version`, `bad_request`, `not_found`, `not_a_repo`.
    pub code: String,
    pub message: String,
}

impl Response {
    pub fn ok(id: u64, data: Value) -> Self {
        Self {
            id,
            ok: true,
            data: Some(data),
            error: None,
            v: PROTOCOL,
        }
    }

    pub fn refused(id: u64, code: &str, message: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            data: None,
            error: Some(Refusal {
                code: code.into(),
                message: message.into(),
            }),
            v: PROTOCOL,
        }
    }
}

/// Equal without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Reads one request line: refused for a bad token, another protocol version, or anything that
/// is not one of the [`Request`]s. A path in a request must be a repository's folder. Pure but
/// for the path check (file metadata only).
pub fn check(line: &str, token: &str) -> Result<(u64, Request), Box<Response>> {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        v: u32,
        #[serde(default)]
        token: String,
        #[serde(default)]
        id: u64,
    }
    let head: Head = serde_json::from_str(line)
        .map_err(|_| Box::new(Response::refused(0, "bad_request", "not JSON")))?;
    if !same(&head.token, token) {
        return Err(Box::new(Response::refused(
            head.id,
            "bad_token",
            "wrong token",
        )));
    }
    if head.v != PROTOCOL {
        return Err(Box::new(Response::refused(
            head.id,
            "version",
            format!("the app speaks protocol {PROTOCOL}, the request {}", head.v),
        )));
    }
    let wire: Wire = serde_json::from_str(line)
        .map_err(|e| Box::new(Response::refused(head.id, "bad_request", e.to_string())))?;
    let paths: Vec<&PathBuf> = match &wire.request {
        Request::WindowNew { path: Some(p) } | Request::TabOpen { path: p, .. } => vec![p],
        Request::WorkspaceOpen { paths } => paths.iter().collect(),
        _ => Vec::new(),
    };
    if let Some(p) = paths.into_iter().find(|p| !is_repo_folder(p)) {
        return Err(Box::new(Response::refused(
            head.id,
            "not_a_repo",
            format!("{} is not a repository's folder", p.display()),
        )));
    }
    Ok((wire.id, wire.request))
}

/// An absolute folder holding `.git` (a folder, or a file for a worktree or submodule).
pub fn is_repo_folder(p: &Path) -> bool {
    p.is_absolute() && p.join(".git").exists()
}

/// Serves one connection: each line is a request, each answer a line. `handle` runs it (the app
/// hands it to its main thread and waits).
pub fn serve_conn(
    conn: endpoint::Conn,
    token: &str,
    handle: &(dyn Fn(Request) -> Result<Value, Refusal> + Send + Sync),
) {
    let Ok(writer) = conn.try_clone() else {
        return;
    };
    let mut writer = writer;
    let reader = BufReader::new(conn);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = match check(&line, token) {
            Err(r) => *r,
            Ok((id, req)) => match handle(req) {
                Ok(data) => Response::ok(id, data),
                Err(r) => Response::refused(id, &r.code, r.message),
            },
        };
        let mut text = serde_json::to_string(&resp).unwrap_or_default();
        text.push('\n');
        if writer.write_all(text.as_bytes()).is_err() || writer.flush().is_err() {
            break;
        }
    }
}

/// The server half: binds the endpoint for `data_dir`, writes `control.json`, and answers on
/// background threads until the process ends. `Err` when another app already serves this data
/// folder (or the endpoint cannot be made).
pub fn start(
    data_dir: &Path,
    handle: std::sync::Arc<dyn Fn(Request) -> Result<Value, Refusal> + Send + Sync>,
) -> std::io::Result<Info> {
    let name = endpoint::name(data_dir)?;
    let listener = endpoint::Listener::bind(&name)?;
    let info = Info {
        pid: std::process::id(),
        endpoint: name,
        protocol: PROTOCOL,
        token: new_token()?,
    };
    write_info(data_dir, &info)?;
    let token = info.token.clone();
    std::thread::Builder::new()
        .name("control".into())
        .spawn(move || {
            let mut listener = listener;
            loop {
                match listener.accept() {
                    Ok(conn) => {
                        let (token, handle) = (token.clone(), handle.clone());
                        let _ = std::thread::Builder::new()
                            .name("control-conn".into())
                            .spawn(move || serve_conn(conn, &token, &*handle));
                    }
                    Err(e) => {
                        tracing::warn!("control channel: {e}");
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                }
            }
        })?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(v: u32, token: &str, cmd: &str) -> String {
        format!(r#"{{"v":{v},"token":"{token}","id":7,{cmd}}}"#)
    }

    #[test]
    fn requests_parse_and_bad_ones_are_refused() {
        let t = "abc";
        assert_eq!(
            check(&line(1, t, r#""cmd":"ping""#), t).unwrap(),
            (7, Request::Ping)
        );
        assert_eq!(
            check(&line(1, t, r#""cmd":"tab-focus","args":{"id":3}"#), t).unwrap(),
            (7, Request::TabFocus { id: 3 })
        );
        let code = |r: Result<(u64, Request), Box<Response>>| r.unwrap_err().error.unwrap().code;
        assert_eq!(
            code(check(&line(1, "abd", r#""cmd":"ping""#), t)),
            "bad_token"
        );
        assert_eq!(code(check(&line(1, "", r#""cmd":"ping""#), t)), "bad_token");
        assert_eq!(code(check(&line(2, t, r#""cmd":"ping""#), t)), "version");
        assert_eq!(
            code(check(
                &line(1, t, r#""cmd":"run-git","args":{"argv":["reset"]}"#),
                t
            )),
            "bad_request"
        );
        assert_eq!(code(check("nonsense", t)), "bad_request");
        let not_repo = std::env::temp_dir().join("surely-no-repo-here-git-eze");
        let open = format!(
            r#""cmd":"tab-open","args":{{"path":{},"window":null}}"#,
            serde_json::to_string(&not_repo).unwrap()
        );
        assert_eq!(code(check(&line(1, t, &open), t)), "not_a_repo");
        let ws = format!(
            r#""cmd":"workspace-open","args":{{"paths":[{}]}}"#,
            serde_json::to_string(&not_repo).unwrap()
        );
        assert_eq!(code(check(&line(1, t, &ws), t)), "not_a_repo");
    }

    #[test]
    fn tokens_are_random_and_long() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    #[test]
    fn the_server_answers_the_client_and_refuses_a_wrong_token() {
        let data = tempfile::tempdir().unwrap();
        let handle: std::sync::Arc<dyn Fn(Request) -> Result<Value, Refusal> + Send + Sync> =
            std::sync::Arc::new(|r| match r {
                Request::Ping => Ok(serde_json::json!({"pong": true})),
                _ => Err(Refusal {
                    code: "not_found".into(),
                    message: "no".into(),
                }),
            });
        let info = start(data.path(), handle.clone()).unwrap();
        assert_eq!(read_info(data.path()).unwrap(), info);
        // A second server for the same folder cannot take the endpoint.
        assert!(start(data.path(), handle).is_err());
        let r = client::send(data.path(), Request::Ping).unwrap();
        assert_eq!(r["pong"], true);
        let r = client::send(data.path(), Request::TabFocus { id: 1 }).unwrap_err();
        assert!(
            matches!(r, client::Error::Refused(ref x) if x.code == "not_found"),
            "{r:?}"
        );
        // The wrong token, sent by hand.
        let mut conn = endpoint::connect(&info.endpoint).unwrap();
        conn.write_all(line(1, "nope", r#""cmd":"ping""#).as_bytes())
            .unwrap();
        conn.write_all(b"\n").unwrap();
        let mut answer = String::new();
        BufReader::new(conn).read_line(&mut answer).unwrap();
        let resp: Response = serde_json::from_str(&answer).unwrap();
        assert_eq!(resp.error.unwrap().code, "bad_token");
    }
}

//! The client half: finds the running app through `control.json` and sends one request.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use serde_json::Value;

use super::{PROTOCOL, Refusal, Request, Response, Wire};

#[derive(Debug)]
pub enum Error {
    /// No app answered: no `control.json`, or nothing listening at its endpoint.
    NotRunning,
    /// The app speaks another protocol version (`server`).
    Version {
        server: u32,
    },
    /// The app refused the request.
    Refused(Refusal),
    Io(std::io::Error),
}

/// Sends `request` to the app serving `data_dir` and returns its data.
pub fn send(data_dir: &Path, request: Request) -> Result<Value, Error> {
    let info = super::read_info(data_dir).ok_or(Error::NotRunning)?;
    let mut conn = super::endpoint::connect(&info.endpoint).map_err(|_| Error::NotRunning)?;
    let wire = Wire {
        v: PROTOCOL,
        token: info.token,
        id: 1,
        request,
    };
    let mut text = serde_json::to_string(&wire).map_err(|e| Error::Io(e.into()))?;
    text.push('\n');
    conn.write_all(text.as_bytes()).map_err(Error::Io)?;
    conn.flush().map_err(Error::Io)?;
    let mut answer = String::new();
    BufReader::new(conn)
        .read_line(&mut answer)
        .map_err(Error::Io)?;
    if answer.trim().is_empty() {
        return Err(Error::NotRunning);
    }
    let resp: Response =
        serde_json::from_str(&answer).map_err(|e| Error::Io(std::io::Error::other(e)))?;
    if resp.ok {
        return Ok(resp.data.unwrap_or(Value::Null));
    }
    let refusal = resp.error.unwrap_or(Refusal {
        code: "refused".into(),
        message: "refused".into(),
    });
    if refusal.code == "version" {
        return Err(Error::Version { server: resp.v });
    }
    Err(Error::Refused(refusal))
}

/// Whether an app answers for `data_dir`.
pub fn running(data_dir: &Path) -> bool {
    send(data_dir, Request::Ping).is_ok()
}

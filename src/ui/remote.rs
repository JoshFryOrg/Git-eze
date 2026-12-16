//! The app's side of the control channel (`control`): starts the server at launch and runs each
//! request on the main thread. The server's threads only parse and check; a request is handed
//! over a channel and answered from a task polling it, so no blocking work reaches the UI thread
//! and nothing here waits on git.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use gpui_kit::*;
use serde_json::{Value, json};

use super::app_state;
use crate::app::hub;
use crate::app::session::WindowSession;
use crate::control::{self, Refusal, Request};

type Job = (Request, mpsc::Sender<Result<Value, Refusal>>);

/// How long a connection waits for the main thread before giving up.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(30);

fn refusal(code: &str, message: impl Into<String>) -> Refusal {
    Refusal {
        code: code.into(),
        message: message.into(),
    }
}

/// Starts the control channel for this data folder. A second app for the same folder (or an
/// endpoint that cannot be made) leaves the channel off, logged.
pub fn start(cx: &mut App) {
    let Some(data) = crate::app::settings::data_dir() else {
        return;
    };
    let (tx, rx) = mpsc::channel::<Job>();
    let tx = std::sync::Mutex::new(tx);
    let handle = std::sync::Arc::new(move |req: Request| {
        let (answer_tx, answer_rx) = mpsc::channel();
        tx.lock()
            .map_err(|_| refusal("busy", "the app is closing"))?
            .send((req, answer_tx))
            .map_err(|_| refusal("busy", "the app is closing"))?;
        answer_rx
            .recv_timeout(ANSWER_WITHIN)
            .map_err(|_| refusal("busy", "the app did not answer in time"))?
    });
    if let Err(e) = control::start(&data, handle) {
        tracing::warn!("control channel off: {e}");
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(POLL).await;
            while let Ok((req, answer)) = rx.try_recv() {
                let result = cx.update(|cx| run(req, cx));
                let _ = answer.send(result);
            }
        }
    })
    .detach();
}

/// The windows in opening order, each with its tabs.
fn shells(cx: &App) -> Vec<(AnyWindowHandle, Entity<super::shell::Shell>)> {
    app_state::shells(cx)
        .into_iter()
        .filter_map(|(h, s)| Some((h, s.upgrade()?)))
        .collect()
}

fn find_window(id: u64, cx: &App) -> Result<AnyWindowHandle, Refusal> {
    shells(cx)
        .into_iter()
        .map(|(h, _)| h)
        .find(|h| h.window_id().as_u64() == id)
        .ok_or_else(|| refusal("not_found", format!("there is no window {id}")))
}

/// The window and index of tab `id`.
fn find_tab(
    id: u64,
    cx: &App,
) -> Result<(AnyWindowHandle, Entity<super::shell::Shell>, usize), Refusal> {
    for (h, s) in shells(cx) {
        if let Some(ix) = s.read(cx).tab_list(cx).iter().position(|t| t.0 == id) {
            return Ok((h, s, ix));
        }
    }
    Err(refusal("not_found", format!("there is no tab {id}")))
}

fn tab_json(window: u64, active: bool, t: &(u64, Option<PathBuf>, String)) -> Value {
    json!({"id": t.0, "window": window, "path": t.1, "title": t.2, "active": active})
}

/// The tab already showing the repository at `path`.
fn tab_showing(path: &Path, cx: &App) -> Option<u64> {
    let key = hub::key(path);
    shells(cx).into_iter().find_map(|(_, s)| {
        s.read(cx)
            .tab_list(cx)
            .into_iter()
            .find(|t| t.1.as_deref().is_some_and(|r| hub::key(r) == key))
            .map(|t| t.0)
    })
}

fn focus_tab(id: u64, cx: &mut App) -> Result<(), Refusal> {
    let (h, s, ix) = find_tab(id, cx)?;
    let _ = h.update(cx, |_, window, cx| {
        window.activate_window();
        s.update(cx, |s, cx| s.activate(ix, window, cx));
    });
    Ok(())
}

fn run(req: Request, cx: &mut App) -> Result<Value, Refusal> {
    match req {
        Request::Ping => Ok(
            json!({"pid": std::process::id(), "app": env!("CARGO_PKG_VERSION"),
            "protocol": control::PROTOCOL}),
        ),
        Request::WindowList => {
            let list: Vec<Value> = shells(cx)
                .into_iter()
                .map(|(h, s)| {
                    let s = s.read(cx);
                    let wid = h.window_id().as_u64();
                    let active = s.active_index();
                    json!({"id": wid, "title": s.title(cx),
                        "tabs": s.tab_list(cx).iter().enumerate()
                            .map(|(i, t)| tab_json(wid, i == active, t)).collect::<Vec<_>>()})
                })
                .collect();
            Ok(json!({"windows": list}))
        }
        Request::TabList => {
            let mut list = Vec::new();
            for (h, s) in shells(cx) {
                let s = s.read(cx);
                let wid = h.window_id().as_u64();
                let active = s.active_index();
                for (i, t) in s.tab_list(cx).iter().enumerate() {
                    list.push(tab_json(wid, i == active, t));
                }
            }
            Ok(json!({"tabs": list}))
        }
        Request::WindowNew { path } => {
            app_state::open_window(
                WindowSession {
                    tabs: path.clone().into_iter().collect(),
                    ..Default::default()
                },
                cx,
            );
            Ok(json!({"path": path}))
        }
        Request::WindowFocus { id } => {
            let h = find_window(id, cx)?;
            let _ = h.update(cx, |_, window, _| window.activate_window());
            Ok(json!({"id": id}))
        }
        Request::TabOpen { path, window } => {
            if let Some(id) = tab_showing(&path, cx) {
                focus_tab(id, cx)?;
                return Ok(json!({"path": path, "tab": id, "opened": false}));
            }
            let target = match window {
                Some(w) => Some(find_window(w, cx)?),
                None => shells(cx).first().map(|(h, _)| *h),
            };
            match target {
                Some(h) => app_state::add_tab_to(h, Some(path.clone()), cx),
                None => app_state::open_window(
                    WindowSession {
                        tabs: vec![path.clone()],
                        ..Default::default()
                    },
                    cx,
                ),
            }
            Ok(json!({"path": path, "opened": true}))
        }
        Request::WorkspaceOpen { paths } => {
            let mut opened = Vec::new();
            let mut already = Vec::new();
            for p in paths {
                if tab_showing(&p, cx).is_some() {
                    already.push(p);
                } else if !opened.contains(&p) {
                    opened.push(p);
                }
            }
            match shells(cx).first().map(|(h, _)| *h) {
                Some(h) => {
                    for p in &opened {
                        app_state::add_tab_to(h, Some(p.clone()), cx);
                    }
                    let _ = h.update(cx, |_, window, _| window.activate_window());
                }
                None if !opened.is_empty() => app_state::open_window(
                    WindowSession {
                        tabs: opened.clone(),
                        ..Default::default()
                    },
                    cx,
                ),
                None => {}
            }
            Ok(json!({"opened": opened, "already_open": already}))
        }
        Request::TabFocus { id } => {
            focus_tab(id, cx)?;
            Ok(json!({"id": id}))
        }
        Request::TabClose { id } => {
            let (h, s, ix) = find_tab(id, cx)?;
            let _ = h.update(cx, |_, window, cx| {
                s.update(cx, |s, cx| s.close(ix, window, cx));
            });
            Ok(json!({"id": id}))
        }
        Request::TabMove { id, window } => {
            let (h, s, ix) = find_tab(id, cx)?;
            let target = window.map(|w| find_window(w, cx)).transpose()?;
            if target == Some(h) {
                return Ok(json!({"id": id, "changed": false}));
            }
            let _ = h.update(cx, |_, w, cx| {
                s.update(cx, |s, cx| match target {
                    Some(t) => s.move_to_window(ix, t, w, cx),
                    None => s.move_to_new_window(ix, w, cx),
                });
            });
            Ok(json!({"id": id, "changed": true}))
        }
        Request::LogCommands => {
            let mut entries = Vec::new();
            for (h, s) in shells(cx) {
                let s = s.read(cx);
                let wid = h.window_id().as_u64();
                for ((tab, _, _), log) in s.tab_list(cx).iter().zip(s.command_logs(cx)) {
                    for (index, e) in log.snapshot().into_iter().enumerate() {
                        entries.push(json!({"window": wid, "tab": tab, "index": index,
                            "command": e.display,
                            "exit": e.exit_code, "ms": e.duration.as_millis(),
                            "background": e.background}));
                    }
                }
            }
            Ok(json!({"commands": entries}))
        }
    }
}

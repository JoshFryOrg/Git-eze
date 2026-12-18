//! Playing a video inside the app (plan `file-preview`, P7b; maintainer, 2026-12-17: "full
//! playback, with no bundled decoder that needs licensing"). Each operating system's own media
//! framework decodes and plays the sound: Media Foundation's Media Engine on Windows
//! (`windows.rs`), AVFoundation on macOS (`apple.rs`), GStreamer on Linux, loaded at run time
//! so the app still starts without it (`gstreamer.rs`). No decoder ships with the app.
//!
//! A [`Player`] owns one video on its own thread, because the frameworks' objects belong to
//! the thread that made them. The view sends [`Command`]s and reads the latest [`Frame`] and
//! [`Status`] from a shared slot at its own frame rate; nothing here touches the UI.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(target_os = "macos")]
mod apple;
#[cfg(all(unix, not(target_os = "macos")))]
mod gstreamer;
#[cfg(windows)]
mod windows;

/// One decoded picture: `width` x `height` pixels, four bytes each in blue, green, red, alpha
/// order (what gpui draws), rows packed with no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Frame {
    /// Copies a picture whose rows are `stride` bytes apart into a packed frame; `None` when
    /// the buffer is too small for the size it claims.
    pub fn from_rows(width: u32, height: u32, stride: usize, data: &[u8]) -> Option<Frame> {
        let row = width as usize * 4;
        if width == 0 || height == 0 || stride < row {
            return None;
        }
        let need = stride * (height as usize - 1) + row;
        if data.len() < need {
            return None;
        }
        let mut bgra = Vec::with_capacity(row * height as usize);
        for y in 0..height as usize {
            bgra.extend_from_slice(&data[y * stride..y * stride + row]);
        }
        Some(Frame {
            width,
            height,
            bgra,
        })
    }
}

/// What the view shows besides the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub position: Duration,
    /// `None` until the framework has read the file's length.
    pub duration: Option<Duration>,
    pub playing: bool,
    pub ended: bool,
    pub muted: bool,
    /// Why the video cannot play, in the framework's words.
    pub error: Option<String>,
}

/// What the view asks of a player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    /// Jump to this far through the video, from 0 to 1.
    Seek(f32),
    Mute(bool),
}

/// One OS framework playing one file. Called only from the player's thread.
pub(crate) trait Backend {
    fn play(&mut self);
    fn pause(&mut self);
    fn seek(&mut self, to: Duration);
    fn set_muted(&mut self, muted: bool);
    fn position(&mut self) -> Duration;
    fn duration(&mut self) -> Option<Duration>;
    fn ended(&mut self) -> bool;
    /// The framework's error, once it has one.
    fn error(&mut self) -> Option<String>;
    /// The picture now showing, when it differs from the last one returned.
    fn frame(&mut self) -> Option<Frame>;
}

/// Opens `path` with this OS's framework, on the calling thread.
#[cfg(windows)]
fn open_backend(path: &Path) -> Result<Box<dyn Backend>, String> {
    windows::open(path)
}

#[cfg(target_os = "macos")]
fn open_backend(path: &Path) -> Result<Box<dyn Backend>, String> {
    apple::open(path)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_backend(path: &Path) -> Result<Box<dyn Backend>, String> {
    gstreamer::open(path)
}

/// What the player's thread shares with the view.
#[derive(Default)]
struct Shared {
    frame: Option<Arc<Frame>>,
    /// Counts new frames, so the view can tell one it has not drawn.
    frame_no: u64,
    status: Status,
}

/// A video playing on its own thread. Dropping it stops the video and ends the thread.
pub struct Player {
    tx: Sender<Command>,
    shared: Arc<Mutex<Shared>>,
}

/// How often the player's thread looks for a new picture: a display's frame rate.
const TICK: Duration = Duration::from_millis(16);

impl Player {
    /// Starts playing `path` (paused at the start when `autoplay` is false).
    pub fn start(path: PathBuf, autoplay: bool) -> Player {
        Self::start_with(move || open_backend(&path), autoplay)
    }

    /// Starts a player over any backend `open` makes on the player's thread (tests use a fake).
    pub(crate) fn start_with(
        open: impl FnOnce() -> Result<Box<dyn Backend>, String> + Send + 'static,
        autoplay: bool,
    ) -> Player {
        let (tx, rx) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let theirs = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("video".into())
            .spawn(move || run(open, autoplay, &rx, &theirs));
        if let Err(e) = spawned {
            shared.lock().expect("player state").status.error = Some(e.to_string());
        }
        Player { tx, shared }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    pub fn status(&self) -> Status {
        self.shared.lock().expect("player state").status.clone()
    }

    /// The latest picture and its number, when it is newer than `seen`.
    pub fn frame_after(&self, seen: u64) -> Option<(u64, Arc<Frame>)> {
        let s = self.shared.lock().expect("player state");
        (s.frame_no > seen)
            .then(|| s.frame.clone().map(|f| (s.frame_no, f)))
            .flatten()
    }
}

/// The player's thread: opens the file, then applies commands and copies out each new picture
/// until the [`Player`] is dropped (its sender closes).
fn run(
    open: impl FnOnce() -> Result<Box<dyn Backend>, String>,
    autoplay: bool,
    rx: &Receiver<Command>,
    shared: &Mutex<Shared>,
) {
    let mut backend = match open() {
        Ok(b) => b,
        Err(e) => {
            shared.lock().expect("player state").status.error = Some(e);
            return;
        }
    };
    let mut status = Status::default();
    if autoplay {
        backend.play();
        status.playing = true;
    }
    loop {
        match rx.recv_timeout(TICK) {
            Ok(c) => apply(backend.as_mut(), &mut status, c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(c) = rx.try_recv() {
            apply(backend.as_mut(), &mut status, c);
        }
        let frame = backend.frame();
        status.position = backend.position();
        status.duration = backend.duration();
        status.error = backend.error();
        if backend.ended() && !status.ended {
            status.ended = true;
            status.playing = false;
        }
        let mut s = shared.lock().expect("player state");
        if let Some(f) = frame {
            s.frame = Some(Arc::new(f));
            s.frame_no += 1;
        }
        s.status = status.clone();
    }
}

fn apply(backend: &mut dyn Backend, status: &mut Status, command: Command) {
    match command {
        Command::Play => {
            if status.ended {
                // Play after the end starts again, as players do.
                backend.seek(Duration::ZERO);
                status.ended = false;
            }
            backend.play();
            status.playing = true;
        }
        Command::Pause => {
            backend.pause();
            status.playing = false;
        }
        Command::Seek(at) => {
            if let Some(d) = backend.duration() {
                backend.seek(d.mul_f32(at.clamp(0., 1.)));
                status.ended = false;
            }
        }
        Command::Mute(m) => {
            backend.set_muted(m);
            status.muted = m;
        }
    }
}

/// A time as the player's clock shows it: `m:ss`, or `h:mm:ss` from an hour. Pure.
pub fn clock(t: Duration) -> String {
    let s = t.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// How far through the video `position` is, from 0 to 1 (0 while the length is unknown). Pure.
pub fn progress(status: &Status) -> f32 {
    match status.duration {
        Some(d) if !d.is_zero() => (status.position.as_secs_f32() / d.as_secs_f32()).clamp(0., 1.),
        _ => 0.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A backend that counts frames by its position and records what it was asked.
    struct Fake {
        at: Duration,
        playing: bool,
        muted: bool,
        last: Option<Duration>,
        log: Arc<Mutex<Vec<String>>>,
    }

    impl Backend for Fake {
        fn play(&mut self) {
            self.playing = true;
            self.log.lock().unwrap().push("play".into());
        }
        fn pause(&mut self) {
            self.playing = false;
            self.log.lock().unwrap().push("pause".into());
        }
        fn seek(&mut self, to: Duration) {
            self.at = to;
            self.log
                .lock()
                .unwrap()
                .push(format!("seek {}", to.as_secs()));
        }
        fn set_muted(&mut self, muted: bool) {
            self.muted = muted;
        }
        fn position(&mut self) -> Duration {
            self.at
        }
        fn duration(&mut self) -> Option<Duration> {
            Some(Duration::from_secs(10))
        }
        fn ended(&mut self) -> bool {
            self.at >= Duration::from_secs(10)
        }
        fn error(&mut self) -> Option<String> {
            None
        }
        fn frame(&mut self) -> Option<Frame> {
            if self.last == Some(self.at) {
                return None;
            }
            self.last = Some(self.at);
            Some(Frame {
                width: 1,
                height: 1,
                bgra: vec![self.at.as_secs() as u8, 0, 0, 255],
            })
        }
    }

    fn fake(log: &Arc<Mutex<Vec<String>>>) -> Player {
        let log = log.clone();
        Player::start_with(
            move || {
                Ok(Box::new(Fake {
                    at: Duration::ZERO,
                    playing: false,
                    muted: false,
                    last: None,
                    log,
                }) as Box<dyn Backend>)
            },
            false,
        )
    }

    /// Waits (at most two seconds) for the player's thread to reach `done`.
    fn until(p: &Player, done: impl Fn(&Player) -> bool) {
        let start = Instant::now();
        while !done(p) {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "the player never got there"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn commands_reach_the_backend_and_frames_come_back() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let p = fake(&log);
        until(&p, |p| p.frame_after(0).is_some());
        let (n, first) = p.frame_after(0).unwrap();
        assert_eq!(first.bgra[0], 0);
        assert!(
            p.frame_after(n).is_none(),
            "no new picture without a change"
        );
        p.send(Command::Play);
        p.send(Command::Seek(0.5));
        p.send(Command::Mute(true));
        until(&p, |p| {
            p.status().muted && p.status().position.as_secs() == 5
        });
        let (_, f) = p.frame_after(n).unwrap();
        assert_eq!(f.bgra[0], 5);
        assert!(p.status().playing);
        // Play at the end starts again from the beginning.
        p.send(Command::Seek(1.));
        until(&p, |p| p.status().ended);
        assert!(!p.status().playing);
        p.send(Command::Play);
        until(&p, |p| p.status().playing && p.status().position.is_zero());
        assert_eq!(
            *log.lock().unwrap(),
            ["play", "seek 5", "seek 10", "seek 0", "play"]
        );
    }

    #[test]
    fn an_unplayable_file_says_why() {
        let p = Player::start_with(|| Err("no decoder for this file".into()), true);
        until(&p, |p| p.status().error.is_some());
        assert_eq!(
            p.status().error.as_deref(),
            Some("no decoder for this file")
        );
    }

    #[test]
    fn frames_drop_row_padding_and_refuse_short_buffers() {
        // Two pixels wide, rows padded to 12 bytes.
        let data: Vec<u8> = (0..24).collect();
        let f = Frame::from_rows(2, 2, 12, &data).unwrap();
        assert_eq!(
            f.bgra,
            [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]
        );
        assert!(Frame::from_rows(2, 2, 12, &data[..19]).is_none());
        assert!(Frame::from_rows(2, 2, 4, &data).is_none());
        assert!(Frame::from_rows(0, 2, 8, &data).is_none());
    }

    #[test]
    fn clock_and_progress() {
        assert_eq!(clock(Duration::from_secs(65)), "1:05");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
        let mut s = Status::default();
        assert_eq!(progress(&s), 0.);
        s.duration = Some(Duration::from_secs(10));
        s.position = Duration::from_secs(5);
        assert_eq!(progress(&s), 0.5);
        s.position = Duration::from_secs(20);
        assert_eq!(progress(&s), 1.);
    }

    /// A real video through this OS's framework (needs `GIT_EZE_TEST_VIDEO` naming a short
    /// video file; skipped otherwise): it reports a length and draws a picture of its size.
    #[test]
    fn plays_a_real_video_when_one_is_given() {
        let Some(path) = std::env::var_os("GIT_EZE_TEST_VIDEO") else {
            return;
        };
        let p = Player::start(PathBuf::from(path), true);
        let start = Instant::now();
        let mut frames = 0;
        let mut seen = 0;
        while start.elapsed() < Duration::from_secs(3) {
            if let Some((n, f)) = p.frame_after(seen) {
                seen = n;
                frames += 1;
                assert!(f.width > 0 && f.height > 0);
                assert_eq!(f.bgra.len(), (f.width * f.height * 4) as usize);
                // A real picture, not a blank one: its colours vary.
                let first = &f.bgra[..3];
                assert!(
                    f.bgra.chunks(4).any(|px| &px[..3] != first),
                    "a blank picture"
                );
            }
            assert_eq!(p.status().error, None);
            std::thread::sleep(Duration::from_millis(10));
        }
        let st = p.status();
        assert!(st.duration.is_some(), "no length read: {st:?}");
        assert!(frames > 10, "only {frames} pictures in three seconds");
        assert!(st.position > Duration::from_millis(500), "{st:?}");
    }
}

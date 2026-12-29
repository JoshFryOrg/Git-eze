//! Real shells in real pseudoterminals, in throwaway folders: no window is needed or opened.

use std::path::Path;
use std::time::{Duration, Instant};

use super::*;
use crate::terminal::colours::sample;
use crate::terminal::shell::Launch;

const SIZE: Size = Size {
    cols: 80,
    rows: 24,
    cell: (8, 16),
};

/// The plainest shell of the system, which starts at once and reads none of the user's files.
fn plain_shell() -> Launch {
    let (program, args) = if cfg!(windows) {
        // `/d`: none of the user's autorun commands.
        (std::env::var_os("ComSpec").unwrap(), vec!["/d".to_string()])
    } else {
        ("/bin/sh".into(), Vec::new())
    };
    Launch {
        program: program.into(),
        args,
    }
}

fn open(folder: &Path) -> Session {
    let start = Start {
        launch: plain_shell(),
        folder: folder.to_path_buf(),
        env: vec![("GIT_EZE_SAID".into(), "from-the-app".into())],
        size: SIZE,
        palette: sample(),
    };
    Session::start(start).expect("a terminal").0
}

fn text(s: &Session) -> String {
    s.screen(&sample()).text()
}

fn wait(what: &str, s: &Session, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < until, "{what}; it shows:\n{}", text(s));
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn say(s: &Session, line: &str) {
    s.type_bytes(format!("{line}\r").into_bytes());
}

#[test]
fn a_shell_starts_in_the_folder_answers_and_ends_with_its_code() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("here-it-is.txt"), "").unwrap();
    let s = open(dir.path());
    say(&s, if cfg!(windows) { "dir /b" } else { "ls" });
    wait("the folder's file", &s, || {
        text(&s).contains("here-it-is.txt")
    });
    let var = if cfg!(windows) {
        "echo [%GIT_EZE_SAID%] [%TERM%]"
    } else {
        "echo [$GIT_EZE_SAID] [$TERM]"
    };
    say(&s, var);
    wait("the variables", &s, || {
        text(&s).contains("[from-the-app] [xterm-256color]")
    });
    assert_eq!((s.ended(), s.exit_code()), (false, None));
    assert_eq!(s.running(), Vec::<String>::new());
    say(&s, "exit 3");
    wait("the end", &s, || s.ended());
    assert_eq!(s.exit_code(), Some(3));
    // Typing into a finished terminal does nothing.
    say(&s, "more");
}

#[test]
fn a_new_size_reaches_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = open(dir.path());
    let ask = if cfg!(windows) {
        "powershell -NoProfile -Command \"'w=' + [Console]::WindowWidth\""
    } else {
        "echo w=$(stty size | cut -d' ' -f2)"
    };
    s.resize(Size { cols: 101, ..SIZE });
    say(&s, ask);
    wait("the new width", &s, || text(&s).contains("w=101"));
    assert_eq!(s.size().cols, 101);
}

/// Closing the tab drops the session: the shell and what it runs are gone soon after.
#[test]
fn closing_leaves_nothing_running() {
    let dir = tempfile::tempdir().unwrap();
    let s = open(dir.path());
    let (long, name) = if cfg!(windows) {
        ("ping -n 120 127.0.0.1", "ping")
    } else {
        ("sleep 120", "sleep")
    };
    say(&s, long);
    wait("the program to run", &s, || s.running() == [name]);
    let processes = s.processes.clone().unwrap();
    assert!(processes.left() >= 2);
    let closed = Instant::now();
    drop(s);
    // Never waits for the shell, whatever it does.
    assert!(closed.elapsed() < Duration::from_millis(500));
    let until = Instant::now() + Duration::from_secs(20);
    while processes.left() > 0 {
        assert!(Instant::now() < until, "{} left", processes.left());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Behind a prompt, these count as running: closing asks about them, and ends them.
#[cfg(unix)]
#[test]
fn jobs_in_the_background_or_paused_are_named_and_ended() {
    let dir = tempfile::tempdir().unwrap();
    let s = open(dir.path());
    // `tail` waits in the background, `sleep` is stopped as Ctrl+Z does.
    say(&s, "tail -f /dev/null &");
    say(&s, "sleep 120 &");
    let both = || s.running() == ["sleep", "tail"];
    wait("both jobs", &s, both);
    // `%2`: the old bash that is `/bin/sh` on macOS takes the `!` of `$!;` for its history.
    say(&s, "kill -STOP %2; echo at-the-$((1 + 1))nd-prompt");
    wait("the prompt", &s, || text(&s).contains("at-the-2nd-prompt"));
    assert!(both());
    let processes = s.processes.clone().unwrap();
    assert_eq!(processes.left(), 3);
    drop(s);
    let until = Instant::now() + Duration::from_secs(20);
    while processes.left() > 0 {
        assert!(Instant::now() < until, "{} left", processes.left());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Killed is not left: there may be something to read, whatever was typed before.
#[cfg(unix)]
#[test]
fn a_killed_shell_failed_and_a_left_one_did_not() {
    let dir = tempfile::tempdir().unwrap();
    for (line, failed) in [("kill -KILL $$", true), ("false; exit", false)] {
        let s = open(dir.path());
        say(&s, line);
        wait("the end", &s, || s.ended());
        assert_eq!(s.failed(), failed, "{line}: {:?}", s.exit_code());
    }
}

/// A program printing without end: the view is never kept waiting, and only so much is kept.
#[test]
fn a_flood_neither_blocks_the_view_nor_grows_without_end() {
    let dir = tempfile::tempdir().unwrap();
    let lines = "a line of output that goes on and on\r\n".repeat(1000);
    std::fs::write(dir.path().join("lines.txt"), lines).unwrap();
    let s = open(dir.path());
    say(
        &s,
        if cfg!(windows) {
            // Printing a file: `cmd` takes milliseconds over each `echo`.
            "for /L %i in (1,1,1000000) do @type lines.txt"
        } else {
            "while :; do echo a line of output that goes on and on; done"
        },
    );
    let palette = sample();
    let mut slowest = Duration::ZERO;
    let until = Instant::now() + Duration::from_secs(60);
    let mut kept = 0;
    while kept < SCROLLBACK {
        assert!(Instant::now() < until, "only {kept} lines came");
        let at = Instant::now();
        kept = s.screen(&palette).kept;
        slowest = slowest.max(at.elapsed());
        std::thread::sleep(Duration::from_millis(16));
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.screen(&palette).kept, SCROLLBACK);
    assert!(slowest < Duration::from_millis(500), "waited {slowest:?}");
    // Ctrl+C still gets through.
    s.type_bytes(vec![3]);
    let echo = "echo still-here";
    wait("the shell to answer again", &s, || {
        say(&s, echo);
        std::thread::sleep(Duration::from_millis(300));
        text(&s).lines().any(|l| l.trim() == "still-here")
    });
}

#[test]
fn a_program_that_never_reads_its_answers_does_not_pile_them_up() {
    let (shared, _woken) = Shared::new(SIZE, sample());
    assert!(shared.may_reply());
    shared.waiting.store(REPLIES_MAX + 1, Ordering::Relaxed);
    assert!(!shared.may_reply());
    shared.written(REPLIES_MAX);
    assert!(shared.may_reply());
    shared.written(usize::MAX);
    assert_eq!(shared.waiting.load(Ordering::Relaxed), 0);
}

#[test]
fn a_shell_that_is_not_there_is_an_error_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let start = Start {
        launch: Launch {
            program: dir.path().join("no-such-shell.exe"),
            args: Vec::new(),
        },
        folder: dir.path().to_path_buf(),
        env: Vec::new(),
        size: SIZE,
        palette: sample(),
    };
    assert!(Session::start(start).is_err());
}

#[test]
fn any_window_gives_a_size_the_system_takes() {
    let s = Size::fitting(800., 400., 8., 16.);
    assert_eq!((s.cols, s.rows), (100, 25));
    for (w, h, cw, ch) in [
        (0., 0., 0., 0.),
        (-5., -5., 8., 16.),
        (1e9, 1e9, 1., 1.),
        (1e9, 1e9, 500., 500.),
        (f32::NAN, 10., 8., 16.),
    ] {
        let s = Size::fitting(w, h, cw, ch);
        assert!((2..=1000).contains(&s.cols) && (1..=500).contains(&s.rows));
        assert!(s.cols * usize::from(s.cell.0) <= usize::from(u16::MAX));
        assert!(s.rows * usize::from(s.cell.1) <= usize::from(u16::MAX));
    }
}

/// The library reports an exit only to a loop that is already waiting
/// (`issues/alacritty-terminal-early-exit.md`).
#[cfg(windows)]
#[test]
fn a_shell_gone_before_the_loop_starts_is_reported() {
    use alacritty_terminal::tty::{ChildEvent, EventedPty as _, EventedReadWrite as _};
    let system = std::env::var_os("SystemRoot").unwrap();
    let launch = Launch {
        program: Path::new(&system).join(r"System32\findstr.exe"),
        args: Vec::new(),
    };
    let options = tty::Options {
        shell: Some(tty::Shell::new(program_text(&launch), Vec::new())),
        ..Default::default()
    };
    let pty = tty::new(&options, SIZE.window(), 0).unwrap();
    let processes = watch(&pty, &launch);
    let mut source = crate::terminal::pty::Real { pty, processes };
    // Long gone, its exit queued with nobody listening.
    std::thread::sleep(Duration::from_secs(1));
    let poller = Arc::new(polling::Poller::new().unwrap());
    // SAFETY: `source` outlives the poller's use of it, and is taken out below.
    unsafe {
        source.register(
            &poller,
            polling::Event::readable(0),
            polling::PollMode::Level,
        )
    }
    .unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let mut events = polling::Events::new();
    let mut told = false;
    while !told && Instant::now() < until {
        events.clear();
        (poller.wait(&mut events, Some(Duration::from_millis(200)))).unwrap();
        told = events.iter().any(|e| e.key == tty::PTY_CHILD_EVENT_TOKEN);
    }
    assert!(told, "the loop is woken for the exit");
    let end = source.next_child_event();
    assert!(matches!(end, Some(ChildEvent::Exited(_))), "{end:?}");
    source.deregister(&poller).unwrap();
}

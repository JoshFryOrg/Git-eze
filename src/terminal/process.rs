//! What is running in a terminal, asked before it is closed, and making sure nothing it started
//! is left behind afterwards. The shell itself, and shells waiting inside it, do not count.

#[cfg(unix)]
pub use unix::Processes;
#[cfg(windows)]
pub use windows::Processes;

/// How long a program has to end by itself once its terminal is gone, before it is stopped.
const GRACE: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(any(windows, test))]
mod tree {
    use std::collections::HashMap;

    /// One process: the one that started it, and its name without `.exe`, in lower case.
    #[derive(Clone, Debug)]
    pub struct Process {
        pub parent: u32,
        pub name: String,
    }

    /// Helpers that serve every terminal and outlive the one that started them.
    const AGENTS: [&str; 7] = [
        "conhost",
        "openconsole",
        "ssh-agent",
        "gpg-agent",
        "dirmngr",
        "keyboxd",
        "scdaemon",
    ];

    /// Those of `candidates` that belong to the shell: started by it, or by something it started.
    /// A program with its own window (and whatever it started) goes on without the terminal, so it
    /// is left out; so is one that cut itself loose, unless `loose` (Git Bash's programs always
    /// look so).
    pub fn belonging(
        shell: u32,
        candidates: &[u32],
        all: &HashMap<u32, Process>,
        windowed: &dyn Fn(u32) -> bool,
        loose: bool,
    ) -> Vec<u32> {
        let belongs = |pid: u32| {
            let mut at = pid;
            // Deep enough for any real chain; an endless one cannot hang the app.
            for _ in 0..64 {
                let Some(p) = all.get(&at) else {
                    return loose && at != pid;
                };
                if AGENTS.contains(&p.name.as_str()) || windowed(at) {
                    return false;
                }
                if p.parent == shell {
                    return true;
                }
                at = p.parent;
            }
            false
        };
        candidates
            .iter()
            .copied()
            .filter(|&pid| pid != shell && belongs(pid))
            .collect()
    }

    /// Whether a Windows program file (its first bytes) is one with windows rather than a console.
    pub fn is_windowed(file: &[u8]) -> Option<bool> {
        let at = u32::from_le_bytes(file.get(0x3c..0x40)?.try_into().ok()?) as usize;
        if file.get(at..at.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        // The optional header follows the 20-byte file header; "Subsystem" is 68 bytes into it.
        let sub = file.get(at + 92..at + 94)?;
        Some(u16::from_le_bytes([sub[0], sub[1]]) == 2)
    }
}

#[cfg(windows)]
mod windows {
    use std::collections::HashMap;
    use std::io::Read as _;
    use std::os::windows::ffi::OsStringExt as _;
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicProcessIdList,
        QueryInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        QueryFullProcessImageNameW, TerminateProcess,
    };

    use super::tree::{Process, belonging, is_windowed};
    use crate::terminal::shell::is_shell;

    /// A handle closed when dropped.
    struct Handle(HANDLE);
    // SAFETY: a kernel handle may be used and closed from any thread.
    unsafe impl Send for Handle {}
    unsafe impl Sync for Handle {}

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32, access: u32) -> Option<Handle> {
        // SAFETY: no pointers are passed; a null result is checked.
        let h = unsafe { OpenProcess(access, 0, pid) };
        (!h.is_null()).then_some(Handle(h))
    }

    /// The shell and everything started from it, gathered by Windows in a job of its own.
    #[derive(Clone)]
    pub struct Processes {
        job: Option<Arc<Handle>>,
        shell: u32,
        loose: bool,
    }

    impl Processes {
        pub fn watch(shell: u32, loose: bool) -> Self {
            // SAFETY: null attributes and name are allowed; the result is checked.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            let job = (!job.is_null()).then(|| Handle(job)).filter(|job| {
                open(shell, PROCESS_SET_QUOTA | PROCESS_TERMINATE)
                    // SAFETY: both handles are open.
                    .is_some_and(|p| unsafe { AssignProcessToJobObject(job.0, p.0) } != 0)
            });
            Self {
                job: job.map(Arc::new),
                shell,
                loose,
            }
        }

        fn in_job(&self) -> Vec<u32> {
            const ROOM: usize = 1024;
            /// `JOBOBJECT_BASIC_PROCESS_ID_LIST` with room for more than one id.
            #[repr(C)]
            struct List {
                assigned: u32,
                listed: u32,
                ids: [usize; ROOM],
            }
            let Some(job) = &self.job else {
                return Vec::new();
            };
            let mut list = List {
                assigned: 0,
                listed: 0,
                ids: [0; ROOM],
            };
            // SAFETY: `list` has the documented layout and its true size is passed. When there are
            // more processes than room, Windows fills what fits.
            unsafe {
                QueryInformationJobObject(
                    job.0,
                    JobObjectBasicProcessIdList,
                    (&raw mut list).cast(),
                    size_of::<List>() as u32,
                    std::ptr::null_mut(),
                )
            };
            let n = (list.listed as usize).min(ROOM);
            list.ids[..n].iter().map(|&id| id as u32).collect()
        }

        /// The processes that end with the terminal, and their names.
        fn belonging(&self) -> Vec<(u32, String)> {
            let all = every_process();
            let ids = self.in_job();
            belonging(self.shell, &ids, &all, &windowed, self.loose)
                .into_iter()
                .filter_map(|pid| Some((pid, all.get(&pid)?.name.clone())))
                .collect()
        }

        /// The names of the programs running now, shells left out.
        pub fn running(&self) -> Vec<String> {
            let mut names: Vec<String> = self
                .belonging()
                .into_iter()
                .map(|(_, name)| name)
                .filter(|name| !is_shell(name))
                .collect();
            names.sort();
            names.dedup();
            names
        }

        /// How many processes are still there (tests).
        #[cfg(test)]
        pub fn left(&self) -> usize {
            self.in_job().len()
        }

        /// Called as the terminal closes: Windows ends the console's programs, and any that is
        /// still there after [`GRACE`](super::GRACE) is stopped.
        pub fn finish(&self) {
            let mut left: Vec<u32> = self.belonging().into_iter().map(|(pid, _)| pid).collect();
            left.push(self.shell);
            let me = self.clone();
            let ended = std::thread::Builder::new()
                .name("terminal-end".into())
                .spawn(move || {
                    let until = std::time::Instant::now() + super::GRACE;
                    loop {
                        // Only ids still in the job: Windows gives a finished process's id away.
                        let here = me.in_job();
                        left.retain(|pid| here.contains(pid));
                        if left.is_empty() {
                            return;
                        }
                        if std::time::Instant::now() >= until {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    for pid in left {
                        if let Some(p) = open(pid, PROCESS_TERMINATE) {
                            // SAFETY: the handle is open with the right to do this.
                            unsafe { TerminateProcess(p.0, 1) };
                        }
                    }
                });
            if let Err(e) = ended {
                tracing::warn!("could not wait for a terminal's programs to end: {e}");
            }
        }
    }

    fn every_process() -> HashMap<u32, Process> {
        let mut out = HashMap::new();
        // SAFETY: the entry's size is set as documented, and the handle is closed by `Handle`.
        unsafe {
            let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if h == INVALID_HANDLE_VALUE {
                return out;
            }
            let h = Handle(h);
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(h.0, &mut e);
            while more != 0 {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
                let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
                out.insert(
                    e.th32ProcessID,
                    Process {
                        parent: e.th32ParentProcessID,
                        name,
                    },
                );
                more = Process32NextW(h.0, &mut e);
            }
        }
        out
    }

    /// Whether the process's program is one with windows (an editor started from the terminal).
    fn windowed(pid: u32) -> bool {
        let read = || {
            let p = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            // SAFETY: the buffer and its length match.
            let ok = unsafe { QueryFullProcessImageNameW(p.0, 0, path.as_mut_ptr(), &mut len) };
            if ok == 0 {
                return None;
            }
            let path = std::ffi::OsString::from_wide(&path[..len as usize]);
            let mut head = Vec::new();
            std::fs::File::open(path)
                .ok()?
                .take(4096)
                .read_to_end(&mut head)
                .ok()?;
            is_windowed(&head)
        };
        read().unwrap_or(false)
    }
}

#[cfg(unix)]
mod unix {
    use std::os::fd::{AsRawFd as _, OwnedFd};
    use std::sync::Arc;

    use crate::terminal::shell::is_shell;

    /// Helpers a prompt keeps in the background, there for as long as the shell is.
    const PROMPT_HELPERS: [&str; 1] = ["gitstatusd"];

    /// The shell and its terminal, asked which program is in front.
    #[derive(Clone)]
    pub struct Processes {
        terminal: Option<Arc<OwnedFd>>,
        shell: i32,
    }

    impl Processes {
        pub fn watch(shell: u32, terminal: Option<OwnedFd>) -> Self {
            Self {
                terminal: terminal.map(Arc::new),
                shell: shell as i32,
            }
        }

        /// The process group in front, when it is not the shell's own.
        fn front(&self) -> Option<i32> {
            // SAFETY: the descriptor is open for as long as `self`.
            let group = unsafe { libc::tcgetpgrp(self.terminal.as_ref()?.as_raw_fd()) };
            (group > 1 && group != self.shell).then_some(group)
        }

        /// What the shell runs, in front, in the background or paused: every process of its
        /// session outside its own group, as each job has one.
        fn jobs(&self) -> Vec<i32> {
            let ours = |&pid: &i32| {
                // SAFETY: both only ask, and fail for a process that has gone.
                unsafe { libc::getsid(pid) == self.shell && libc::getpgid(pid) != self.shell }
            };
            every_pid().into_iter().filter(ours).collect()
        }

        /// The names of the programs running now, shells left out.
        pub fn running(&self) -> Vec<String> {
            let counts = |name: &String| {
                !name.is_empty()
                    && !is_shell(name.trim_start_matches('-'))
                    && !PROMPT_HELPERS.iter().any(|h| name.starts_with(h))
            };
            let jobs = self.jobs().into_iter();
            let mut names: Vec<String> = jobs.map(name_of).filter(counts).collect();
            names.sort();
            names.dedup();
            names
        }

        /// How many of the shell and what it runs are still there (tests).
        #[cfg(test)]
        pub fn left(&self) -> usize {
            // SAFETY: signal 0 only asks.
            let shell = unsafe { libc::kill(self.shell, 0) } == 0;
            usize::from(shell) + self.jobs().len()
        }

        /// Ends the shell and what it runs: asks all to hang up, and stops the shell and the
        /// program in front when they are still there after [`GRACE`](super::GRACE). A job in the
        /// background that ignores the asking was told to (`nohup`), so it goes on. Runs on the
        /// terminal's own thread, before the shell is waited for.
        pub fn finish(&self) {
            let front = self.front();
            for pid in self.jobs() {
                // SAFETY: a signal to a process just seen in the shell's session. Not every shell
                // passes the hang-up on, and a paused one has to go on to hear it.
                unsafe {
                    libc::kill(pid, libc::SIGHUP);
                    libc::kill(pid, libc::SIGCONT);
                }
            }
            // SAFETY: signals to our own child (not yet waited for, so its id is still its own) and
            // to the group in front of its terminal.
            let send = |signal| unsafe {
                if let Some(g) = front {
                    libc::kill(-g, signal);
                }
                libc::kill(self.shell, signal);
            };
            send(libc::SIGHUP);
            send(libc::SIGCONT);
            let until = std::time::Instant::now() + super::GRACE;
            while !self.shell_ended() {
                if std::time::Instant::now() >= until {
                    send(libc::SIGKILL);
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if let Some(g) = front {
                // SAFETY: as above; the group is gone in the usual case, and then nothing happens.
                unsafe { libc::kill(-g, libc::SIGKILL) };
            }
        }

        /// Whether the shell has ended, leaving it to be waited for.
        fn shell_ended(&self) -> bool {
            // SAFETY: `info` is plain data, filled by the call.
            unsafe {
                let mut info: libc::siginfo_t = std::mem::zeroed();
                let r = libc::waitid(
                    libc::P_PID,
                    self.shell as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                );
                r != 0 || info.si_signo == libc::SIGCHLD
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn every_pid() -> Vec<i32> {
        // SAFETY: with no buffer it only says about how many there are.
        let about = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) }.max(0) as usize;
        // Room for those started in between.
        let mut pids = vec![0i32; about + 256];
        let bytes = size_of_val(pids.as_slice()) as i32;
        // SAFETY: the buffer and its size in bytes match.
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        pids.truncate(n.max(0) as usize);
        pids.retain(|&pid| pid > 0);
        pids
    }

    #[cfg(not(target_os = "macos"))]
    fn every_pid() -> Vec<i32> {
        let entries = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        entries
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .collect()
    }

    #[cfg(target_os = "macos")]
    fn name_of(pid: i32) -> String {
        let mut name = [0u8; 256];
        // SAFETY: the buffer and its length match.
        let n = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
        String::from_utf8_lossy(&name[..n.max(0) as usize]).into_owned()
    }

    #[cfg(not(target_os = "macos"))]
    fn name_of(pid: i32) -> String {
        std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::tree::*;

    #[test]
    fn what_belongs_to_the_shell() {
        // 1 the shell; 2 a program it runs, 3 started by it; 4 an editor, 5 its helper;
        // 6 cut loose (its parent, 99, is gone); 7 a key agent; 8 a script's inner shell.
        let all = [
            (1, 0, "pwsh"),
            (2, 1, "npm"),
            (3, 2, "node"),
            (4, 1, "code"),
            (5, 4, "git"),
            (6, 99, "sleep"),
            (7, 1, "gpg-agent"),
            (8, 1, "cmd"),
        ]
        .into_iter()
        .map(|(pid, parent, name)| {
            let name = name.to_string();
            (pid, Process { parent, name })
        })
        .collect();
        let ids: Vec<u32> = (1..=8).collect();
        let windowed = |pid| pid == 4;
        assert_eq!(belonging(1, &ids, &all, &windowed, false), [2, 3, 8]);
        assert_eq!(belonging(1, &ids, &all, &windowed, true), [2, 3, 6, 8]);
    }

    #[test]
    fn a_loop_of_parents_ends() {
        let all = [(2, 3), (3, 2)]
            .into_iter()
            .map(|(pid, parent)| {
                let name = "x".to_string();
                (pid, Process { parent, name })
            })
            .collect();
        assert!(belonging(1, &[2, 3], &all, &|_| false, true).is_empty());
    }

    #[test]
    fn a_program_with_windows_is_told_from_a_console_one() {
        let mut file = vec![0u8; 512];
        assert_eq!(is_windowed(&file), None);
        file[0x3c] = 0x80;
        file[0x80..0x84].copy_from_slice(b"PE\0\0");
        file[0x80 + 92] = 2;
        assert_eq!(is_windowed(&file), Some(true));
        file[0x80 + 92] = 3;
        assert_eq!(is_windowed(&file), Some(false));
        file[0x3c..0x40].copy_from_slice(&[0xff; 4]);
        assert_eq!(is_windowed(&file), None);
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_programs_are_told_apart() {
        let root = std::env::var("SystemRoot").unwrap();
        for (file, want) in [("explorer.exe", true), (r"System32\cmd.exe", false)] {
            let bytes = std::fs::read(std::path::Path::new(&root).join(file)).unwrap();
            assert_eq!(is_windowed(&bytes[..4096]), Some(want), "{file}");
        }
    }
}

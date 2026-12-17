//! The control channel's endpoint, per platform. Windows: a named pipe whose DACL grants only
//! the current user's SID, remote clients rejected, the first instance claimed
//! (`FILE_FLAG_FIRST_PIPE_INSTANCE`). Unix: a domain socket in a 0700 folder, mode 0600, and the
//! connecting process's uid checked against ours.
//!
//! The name holds a hash of the user and the data folder, so throwaway app runs (their own
//! `GIT_EZE_DATA_DIR`) never answer for the user's real app, and the reverse.

use sha2::{Digest, Sha256};

fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(windows)]
pub use win::{Conn, Listener, connect, current_user_sid, name};

#[cfg(unix)]
pub use unix::{Conn, Listener, connect, name};

#[cfg(windows)]
mod win {
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub type Conn = File;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// The current user's SID as text (`S-1-5-21-...`).
    pub fn current_user_sid() -> io::Result<String> {
        // SAFETY: the token handle is closed below; the buffer outlives every read of the
        // TOKEN_USER inside it; the string ConvertSidToStringSidW allocates is freed with
        // LocalFree after being copied.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut n = 0;
            while *text.add(n) != 0 {
                n += 1;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            Ok(sid)
        }
    }

    /// `\\.\pipe\git-eze-<hash of the user's SID and the data folder>-<protocol>`.
    pub fn name(data_dir: &Path) -> io::Result<String> {
        let sid = current_user_sid()?;
        Ok(format!(
            r"\\.\pipe\git-eze-{}-{}",
            super::short_hash(&format!("{sid}\n{}", data_dir.display())),
            super::super::PROTOCOL
        ))
    }

    /// A security descriptor granting only `sid` (protected: nothing inherited).
    struct Descriptor(PSECURITY_DESCRIPTOR);

    impl Descriptor {
        fn only(sid: &str) -> io::Result<Self> {
            let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: `sddl` is NUL-terminated; the descriptor is freed in Drop.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(sd))
        }
    }

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe { LocalFree(self.0) };
        }
    }

    pub struct Listener {
        name: Vec<u16>,
        sd: Descriptor,
        /// The instance waiting for the next client.
        next: HANDLE,
    }

    // SAFETY: the handle and descriptor are owned by this value and used from one thread at a
    // time (the accept loop).
    unsafe impl Send for Listener {}

    impl Listener {
        fn instance(name: &[u16], sd: &Descriptor, first: bool) -> io::Result<HANDLE> {
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: 0,
            };
            let mut open = PIPE_ACCESS_DUPLEX;
            if first {
                open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
            }
            // SAFETY: `name` is NUL-terminated and `sa` lives across the call.
            let h = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    open,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    &sa,
                )
            };
            if h == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(h)
        }

        /// Claims the pipe name; fails when any other process holds it.
        pub fn bind(name: &str) -> io::Result<Self> {
            let sd = Descriptor::only(&current_user_sid()?)?;
            let name = wide(name);
            let next = Self::instance(&name, &sd, true)?;
            Ok(Self { name, sd, next })
        }

        /// Waits for a client; the connected instance is handed back as a file.
        pub fn accept(&mut self) -> io::Result<Conn> {
            let h = self.next;
            // SAFETY: `h` is a pipe instance this listener created.
            let ok = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
            // SAFETY: reads the calling thread's last error.
            if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
                let e = io::Error::last_os_error();
                // SAFETY: closing our own instance; a fresh one replaces it.
                unsafe { CloseHandle(h) };
                self.next = Self::instance(&self.name, &self.sd, false)?;
                return Err(e);
            }
            self.next = Self::instance(&self.name, &self.sd, false)?;
            // SAFETY: the connected instance is owned by the File from here on.
            Ok(unsafe { File::from_raw_handle(h) })
        }

        #[cfg(test)]
        pub fn handle(&self) -> HANDLE {
            self.next
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // SAFETY: the waiting instance is ours.
            unsafe { CloseHandle(self.next) };
        }
    }

    /// Opens the pipe, waiting briefly while every instance is busy.
    pub fn connect(name: &str) -> io::Result<Conn> {
        let open = || {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
        };
        match open() {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                let w = wide(name);
                // SAFETY: `w` is NUL-terminated.
                unsafe { WaitNamedPipeW(w.as_ptr(), 2000) };
                open()
            }
            other => other,
        }
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
            SE_KERNEL_OBJECT,
        };
        use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};

        use super::*;

        #[test]
        fn the_pipe_grants_only_the_current_user() {
            let dir = tempfile::tempdir().unwrap();
            let name = super::name(dir.path()).unwrap();
            let l = Listener::bind(&name).unwrap();
            // A second claim of the same name fails (the first instance is ours).
            assert!(Listener::bind(&name).is_err());
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let mut text: *mut u16 = std::ptr::null_mut();
            // SAFETY: reads the DACL of our own pipe; both allocations are freed below.
            let sddl = unsafe {
                let r = GetSecurityInfo(
                    l.handle(),
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut sd,
                );
                assert_eq!(r, 0);
                assert_ne!(
                    ConvertSecurityDescriptorToStringSecurityDescriptorW(
                        sd,
                        SDDL_REVISION_1,
                        DACL_SECURITY_INFORMATION,
                        &mut text,
                        std::ptr::null_mut(),
                    ),
                    0
                );
                let mut n = 0;
                while *text.add(n) != 0 {
                    n += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
                LocalFree(text.cast());
                LocalFree(sd);
                s
            };
            let sid = current_user_sid().unwrap();
            // One allow ACE, for this user's SID, nothing inherited.
            assert_eq!(sddl.matches("(A;").count(), 1, "{sddl}");
            assert!(sddl.starts_with("D:P"), "{sddl}");
            // SDDL writes a few well-known accounts as an alias rather than their SID: the
            // built-in Administrator (RID 500, which CI runners use) as LA, Guest (501) as LG.
            let alias = if sid.ends_with("-500") {
                Some("LA")
            } else if sid.ends_with("-501") {
                Some("LG")
            } else {
                None
            };
            let trustee = alias.map_or(sid.clone(), |a| a.to_string());
            assert!(sddl.contains(&format!(";;;{trustee})")), "{sddl}");
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::os::unix::io::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    pub type Conn = UnixStream;

    fn uid() -> u32 {
        // SAFETY: getuid cannot fail.
        unsafe { libc::getuid() }
    }

    /// The folder for the socket: `$XDG_RUNTIME_DIR/git-eze` (Linux, per user, tmpfs), else
    /// `<data>/run`; never a shared `/tmp`.
    fn run_dir(data_dir: &Path) -> PathBuf {
        match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            Some(d) if cfg!(target_os = "linux") => PathBuf::from(d).join("git-eze"),
            _ => data_dir.join("run"),
        }
    }

    /// `<run dir>/<hash of the uid and the data folder>-<protocol>.sock`.
    pub fn name(data_dir: &Path) -> io::Result<String> {
        let file = format!(
            "{}-{}.sock",
            super::short_hash(&format!("{}\n{}", uid(), data_dir.display())),
            super::super::PROTOCOL
        );
        Ok(run_dir(data_dir).join(file).to_string_lossy().into_owned())
    }

    /// The uid of the process at the other end.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn peer_uid(s: &UnixStream) -> io::Result<u32> {
        let mut cred = libc::ucred {
            pid: 0,
            uid: 0,
            gid: 0,
        };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: `cred` and `len` describe a valid ucred buffer for SO_PEERCRED.
        let r = unsafe {
            libc::getsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(cred.uid)
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn peer_uid(s: &UnixStream) -> io::Result<u32> {
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: both out-pointers are valid.
        if unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(uid)
    }

    pub struct Listener(UnixListener);

    impl Listener {
        /// Binds the socket in a 0700 folder with mode 0600. A socket another app still answers
        /// on is left alone (an error); a stale one is replaced.
        pub fn bind(name: &str) -> io::Result<Self> {
            let path = Path::new(name);
            let dir = path.parent().unwrap_or(Path::new("."));
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
            if path.exists() {
                if UnixStream::connect(path).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "another Git-eze answers here",
                    ));
                }
                std::fs::remove_file(path)?;
            }
            let l = UnixListener::bind(path)?;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            Ok(Self(l))
        }

        /// The next client run by this user; anyone else is dropped.
        pub fn accept(&mut self) -> io::Result<Conn> {
            loop {
                let (s, _) = self.0.accept()?;
                match peer_uid(&s) {
                    Ok(u) if u == uid() => return Ok(s),
                    _ => continue,
                }
            }
        }
    }

    pub fn connect(name: &str) -> io::Result<Conn> {
        UnixStream::connect(name)
    }
}

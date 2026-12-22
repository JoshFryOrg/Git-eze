//! A stand-in `glab` for tests: a script that records its arguments, `GLAB_CONFIG_DIR` and
//! `GITLAB_HOST`, and answers `glab <a> <b> ...` with `<a>-<b>.json`, or a `glab api
//! --hostname <h> <path>` GET with `api-<last path segment>.json` (`.err` fails with it on
//! stderr). It never reaches GitLab.

use std::path::{Path, PathBuf};

pub struct FakeGlab {
    pub dir: tempfile::TempDir,
    pub program: PathBuf,
}

impl FakeGlab {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let program = {
            let p = dir.path().join("glab.cmd");
            std::fs::write(
                &p,
                "@echo off\r\n\
                 >>\"%~dp0args.txt\" echo %*\r\n\
                 >>\"%~dp0cfg.txt\" echo c%GLAB_CONFIG_DIR%\r\n\
                 >>\"%~dp0host.txt\" echo h%GITLAB_HOST%\r\n\
                 if not \"%1\"==\"api\" goto cmd\r\n\
                 if not \"%2\"==\"--hostname\" goto cmd\r\n\
                 set \"p=%~4\"\r\n\
                 set \"p=%p:/=\\%\"\r\n\
                 for %%a in (\"%p%\") do set \"k=api-%%~nxa\"\r\n\
                 goto answer\r\n\
                 :cmd\r\n\
                 set \"k=%1-%2\"\r\n\
                 :answer\r\n\
                 if exist \"%~dp0%k%.err\" (\r\n\
                   type \"%~dp0%k%.err\" 1>&2\r\n\
                   exit /b 1\r\n\
                 )\r\n\
                 if exist \"%~dp0%k%.json\" type \"%~dp0%k%.json\"\r\n\
                 exit /b 0\r\n",
            )
            .unwrap();
            p
        };
        #[cfg(unix)]
        let program = {
            let p = dir.path().join("glab");
            std::fs::write(
                &p,
                "#!/bin/sh\n\
                 d=$(dirname \"$0\")\n\
                 echo \"$*\" >> \"$d/args.txt\"\n\
                 echo \"c$GLAB_CONFIG_DIR\" >> \"$d/cfg.txt\"\n\
                 echo \"h$GITLAB_HOST\" >> \"$d/host.txt\"\n\
                 if [ \"$1\" = api ] && [ \"$2\" = --hostname ]; then p=\"$4\"; k=\"api-${p##*/}\"; else k=\"$1-$2\"; fi\n\
                 if [ -f \"$d/$k.err\" ]; then cat \"$d/$k.err\" >&2; exit 1; fi\n\
                 if [ -f \"$d/$k.json\" ]; then cat \"$d/$k.json\"; fi\n\
                 exit 0\n",
            )
            .unwrap();
            crate::git::repo::testutil::make_executable(&p);
            p
        };
        Self { dir, program }
    }

    pub fn answer(&self, cmd: &str, json: &str) {
        std::fs::write(self.dir.path().join(format!("{cmd}.json")), json).unwrap();
    }

    pub fn fail(&self, cmd: &str, stderr: &str) {
        std::fs::write(self.dir.path().join(format!("{cmd}.err")), stderr).unwrap();
    }

    pub fn calls(&self) -> Vec<String> {
        read_lines(&self.dir.path().join("args.txt"))
    }

    pub fn config_dirs(&self) -> Vec<String> {
        read_lines(&self.dir.path().join("cfg.txt"))
    }

    pub fn hosts(&self) -> Vec<String> {
        read_lines(&self.dir.path().join("host.txt"))
    }
}

fn read_lines(p: &Path) -> Vec<String> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .collect()
}

//! The command table: every CLI command, the one list `help --json`, `schema` and (later) the
//! skill are printed from. A test checks it against the argument parser's tree, so a command
//! cannot exist in one and not the other.

/// One command of the command line.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Spec {
    /// `group.verb` (or a lone word for the discovery commands); the `command` field of the
    /// JSON envelope.
    pub id: &'static str,
    pub summary: &'static str,
    /// Loses something when run: needs `--yes`, and `--dry-run` shows what would go.
    pub destructive: bool,
    /// Works on a repository (`--repo`, else `GIT_EZE_REPO`, else the current folder).
    pub needs_repo: bool,
    /// Needs the running app (the control channel).
    pub needs_gui: bool,
    /// What its `data` holds, in a few words.
    pub output: &'static str,
}

const fn spec(id: &'static str, summary: &'static str, output: &'static str) -> Spec {
    Spec {
        id,
        summary,
        destructive: false,
        needs_repo: false,
        needs_gui: false,
        output,
    }
}

const fn destructive(mut s: Spec) -> Spec {
    s.destructive = true;
    s
}

const fn repo(mut s: Spec) -> Spec {
    s.needs_repo = true;
    s
}

pub const COMMANDS: &[Spec] = &[
    spec(
        "version",
        "Versions of Git-eze, its CLI schema, and the git, gh and josh found",
        "{app, cli_schema, git, gh, josh}",
    ),
    spec(
        "help",
        "Every command, or one group's, with its summary",
        "{commands: [Spec]}",
    ),
    spec(
        "schema",
        "Every command with its arguments, output and safety, plus the exit codes",
        "{schema, envelope, exit_codes, commands: [Spec + args]}",
    ),
    spec(
        "settings.list",
        "Every app setting, or with --repo that repository's",
        "{scope, repo?, settings: {key: value}}",
    ),
    spec(
        "settings.get",
        "One setting by key (dotted for nested, e.g. layout.sidebar_width)",
        "{key, value}",
    ),
    spec(
        "settings.set",
        "Changes one setting; the value is JSON, or plain text for a string",
        "{key, value, changed}",
    ),
    destructive(spec(
        "settings.reset",
        "Puts one setting, or every setting, back to its default",
        "{keys: [key], changed}",
    )),
    spec(
        "settings.path",
        "The settings file and folders in use, and which come from an override",
        "{config_dir, file, cache_dir, data_dir, overridden}",
    ),
    spec("theme.get", "The theme", "{theme}"),
    spec(
        "theme.set",
        "Sets the theme: dark, light, midnight, paper or system",
        "{theme, changed}",
    ),
    spec(
        "theme.toggle",
        "Moves to the next theme, as the app's cycle command does",
        "{theme, changed}",
    ),
    spec(
        "repo.list",
        "Recent and pinned repositories",
        "{repos: [{path, pinned, recent}]}",
    ),
    repo(spec(
        "repo.pin",
        "Pins a repository to the top of the welcome screen and switcher",
        "{path, changed}",
    )),
    repo(spec("repo.unpin", "Unpins a repository", "{path, changed}")),
    spec(
        "repo.forget",
        "Takes a repository off the recent and pinned lists (its folder is untouched)",
        "{path, changed}",
    ),
    repo(spec(
        "repo.info",
        "A repository's folder, branch, object format and remembered choices",
        "{path, bare, branch, object_format, pinned, recent, prefs}",
    )),
];

/// The spec for `id`.
pub fn find(id: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|s| s.id == id)
}

/// The groups (the part before the dot), and the lone commands, in table order.
pub fn top_level() -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for s in COMMANDS {
        let top = s.id.split('.').next().unwrap_or(s.id);
        if !out.contains(&top) {
            out.push(top);
        }
    }
    out
}

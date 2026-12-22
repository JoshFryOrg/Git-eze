//! Settings' choice of shell for the built-in terminal.

use std::path::Path;

use super::*;
use crate::terminal::shell;

/// The shells on this computer, the default first.
pub(super) fn shells() -> Vec<PathBuf> {
    shell::found(&shell::here())
}

fn set(shell: Option<PathBuf>) -> impl Fn(&mut App) + 'static {
    move |cx| {
        let shell = shell.clone();
        app_state::update_settings(cx, move |s| s.terminal_shell = shell);
    }
}

/// Automatic, each shell found, one chosen by hand, and choosing another program.
pub(super) fn shell_select(shells: &[PathBuf], chosen: Option<&Path>) -> AnyElement {
    let auto = shells.first().map_or(String::new(), |p| shell::stem(p));
    let mut choices: Vec<Choice> = vec![(
        s::term_shell_auto(&auto).into(),
        chosen.is_none(),
        Rc::new(set(None)),
    )];
    let by_hand = chosen.filter(|c| !shells.iter().any(|s| s == c));
    for path in shells.iter().map(PathBuf::as_path).chain(by_hand) {
        // Two of the same name (a second PowerShell) are told apart by their folders.
        let name = shell::stem(path);
        let twice = shells.iter().filter(|p| shell::stem(p) == name).count() > 1;
        let label = if twice || by_hand == Some(path) {
            path.display().to_string()
        } else {
            name
        };
        choices.push((
            label.into(),
            chosen == Some(path),
            Rc::new(set(Some(path.to_path_buf()))),
        ));
    }
    choices.push((s::TERM_SHELL_CHOOSE.into(), false, Rc::new(choose)));
    select("set-terminal-shell", choices)
}

/// Asks for a program and keeps it as the shell.
fn choose(cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(s::TERM_SHELL_PROMPT.into()),
    });
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = picked.await
            && let Some(path) = paths.into_iter().next()
        {
            cx.update(set(Some(path)));
        }
    })
    .detach();
}

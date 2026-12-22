//! Values a flow asks for when it runs: `{version}` in a branch, tag, message, CI value or
//! program argument. A value is text put in its place, never a command or a pattern.

use super::{Step, hidden};

/// The longest value, and the longest name for one.
const LONGEST: usize = 200;

/// The next `{name}` in `text`: where it starts, its name, and where it ends.
fn next(text: &str) -> Option<(usize, &str, usize)> {
    let mut from = 0;
    while let Some(open) = text[from..].find('{').map(|i| from + i) {
        let rest = &text[open + 1..];
        let len = rest
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        let first = rest.starts_with(|c: char| c.is_ascii_lowercase());
        if first && len <= LONGEST && rest[len..].starts_with('}') {
            return Some((open, &rest[..len], open + len + 2));
        }
        from = open + 1;
    }
    None
}

/// Adds the names `text` asks for to `out`, each once.
fn names_in(mut text: &str, out: &mut Vec<String>) {
    while let Some((_, name, end)) = next(text) {
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
        text = &text[end..];
    }
}

/// What a flow asks for, in the order it is first used.
pub fn names(steps: &[Step]) -> Vec<String> {
    let mut out = Vec::new();
    for s in steps {
        match s {
            Step::Switch { branch } | Step::Merge { branch } => names_in(branch, &mut out),
            Step::Tag { name, message } => {
                names_in(name, &mut out);
                names_in(message, &mut out);
            }
            Step::PushTag { name } => names_in(name, &mut out),
            Step::StartRun { on, inputs, .. } => {
                names_in(on, &mut out);
                inputs.iter().for_each(|(_, v)| names_in(v, &mut out));
            }
            // The program itself is never filled in, only what it is given.
            Step::Command { run } => run.iter().skip(1).for_each(|a| names_in(a, &mut out)),
            Step::Fetch | Step::Pull | Step::Push => {}
        }
    }
    out
}

/// Why a value cannot be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValueError {
    #[error("a value for {0} is needed")]
    Missing(String),
    #[error("the value for {0} is too long, or holds a character that can't be seen")]
    Unusable(String),
    #[error("this flow does not ask for {0}")]
    Unknown(String),
}

/// `given` as this flow can use it: every name it asks for, once each, nothing else.
pub fn check(
    steps: &[Step],
    given: &[(String, String)],
) -> Result<Vec<(String, String)>, ValueError> {
    let names = names(steps);
    if let Some((n, _)) = given.iter().find(|(n, _)| !names.contains(n)) {
        return Err(ValueError::Unknown(n.clone()));
    }
    let one = |name: String| {
        let value = given.iter().rev().find(|(n, _)| *n == name);
        let value = value.map(|(_, v)| v.trim()).unwrap_or_default();
        if value.is_empty() {
            return Err(ValueError::Missing(name));
        }
        if value.chars().count() > LONGEST || hidden(value) {
            return Err(ValueError::Unusable(name));
        }
        let value = value.to_string();
        Ok((name, value))
    };
    names.into_iter().map(one).collect()
}

/// `text` with each `{name}` replaced once; a value that itself looks like one stays as typed.
pub fn fill(text: &str, values: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((open, name, end)) = next(rest) {
        out.push_str(&rest[..open]);
        match values.iter().find(|(n, _)| n == name) {
            Some((_, v)) => out.push_str(v),
            None => out.push_str(&rest[open..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// What to offer for `name`: where it is the end of a tag's name, the version after the
/// repository's newest one.
pub fn suggestion(steps: &[Step], name: &str, tags: &[String]) -> Option<String> {
    let asked = format!("{{{name}}}");
    let before = steps.iter().find_map(|s| match s {
        Step::Tag { name, .. } => name.strip_suffix(asked.as_str()),
        _ => None,
    })?;
    let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
    let next = crate::app::version_order::next(&tags)?;
    next.strip_prefix(before)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests;

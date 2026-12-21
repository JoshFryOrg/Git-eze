//! Markdown from a provider (pull request and issue bodies, comments) made ready for the kit's
//! Markdown view: pictures become links unless already fetched (D1: through the provider's own
//! program, `forge::pictures`), and `@login`, `#123`,
//! `!123` and `AB#123` become links the app routes itself. Code (fenced and inline), existing
//! links, web addresses and HTML tags are left alone: a wrong link is worse than none. Pure.

/// Where an app link made by [`prepare`] goes; read back by [`route`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// `#123`: an issue or pull request of this repository (the provider sends one to the other).
    Ref(u64),
    /// `!123`: a GitLab merge request.
    MergeRequest(u64),
    /// `AB#123`: an Azure Boards work item.
    WorkItem(u64),
    /// `@login`: a user.
    User(String),
    /// Anything else: a web address for the browser.
    Web(String),
}

const SCHEME: &str = "git-eze:";

/// The body with pictures as links and references as app links.
pub fn prepare(body: &str) -> String {
    prepare_with(body, true)
}

/// As [`prepare`]; with `refs` false only pictures change (a file has no repository to link to).
pub fn prepare_with(body: &str, refs: bool) -> String {
    prepare_pictures(body, refs, &|_| false)
}

/// As [`prepare_with`]; a picture whose address `shown` answers true for stays a picture,
/// wrapped in a link to itself (a click still opens it in the browser). `shown` is asked about
/// every picture outside code, in order.
pub fn prepare_pictures(body: &str, refs: bool, shown: &dyn Fn(&str) -> bool) -> String {
    let body = body.replace("\r\n", "\n");
    let mut out = String::with_capacity(body.len() + 64);
    let mut fence: Option<&str> = None;
    for line in body.split_inclusive('\n') {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
            out.push_str(line);
            continue;
        }
        // An indented code block (four spaces) is code too.
        if line.starts_with("    ") || line.starts_with('\t') {
            out.push_str(line);
            continue;
        }
        out.push_str(&inline(line, refs, shown));
    }
    out
}

/// One line outside code blocks.
fn inline(line: &str, refs: bool, shown: &dyn Fn(&str) -> bool) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        let rest = &line[i..];
        // Inline code: copied as is, to its closing run of backticks.
        if b[i] == b'`' {
            let run = rest.bytes().take_while(|&c| c == b'`').count();
            let ticks = &rest[..run];
            match rest[run..].find(ticks) {
                Some(end) => {
                    let stop = i + run + end + run;
                    out.push_str(&line[i..stop]);
                    i = stop;
                }
                None => {
                    out.push_str(ticks);
                    i += run;
                }
            }
            continue;
        }
        // A picture: its alt text as a link to it.
        if rest.starts_with("![")
            && let Some((alt, url, len)) = link_at(&rest[1..])
        {
            out.push_str(&picture(alt, url, shown));
            i += 1 + len;
            continue;
        }
        // An existing link: copied as is.
        if b[i] == b'['
            && let Some((_, _, len)) = link_at(rest)
        {
            out.push_str(&line[i..i + len]);
            i += len;
            continue;
        }
        // An HTML tag: `<img>` becomes a link, others are copied.
        if b[i] == b'<'
            && let Some(end) = rest.find('>')
        {
            let tag = &rest[..=end];
            if tag.len() > 4 && tag[..4].eq_ignore_ascii_case("<img") {
                if let Some(src) = attr(tag, "src") {
                    out.push_str(&picture(attr(tag, "alt").unwrap_or(""), src, shown));
                }
            } else {
                out.push_str(tag);
            }
            i += end + 1;
            continue;
        }
        let boundary = i == 0 || !is_word(b[i - 1]);
        // A web address (bare or `<...>` was above): copied to its end.
        if boundary && (rest.starts_with("https://") || rest.starts_with("http://")) {
            let len = rest
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(rest.len());
            out.push_str(&rest[..len]);
            i += len;
            continue;
        }
        if boundary
            && refs
            && let Some((text, link, len)) = reference(rest)
        {
            out.push_str(&format!("[{text}]({link})"));
            i += len;
            continue;
        }
        let c = rest.chars().next().map_or(1, char::len_utf8);
        out.push_str(&rest[..c]);
        i += c;
    }
    out
}

/// A picture as a linked picture when `shown`, else as its alt text linked to it.
fn picture(alt: &str, url: &str, shown: &dyn Fn(&str) -> bool) -> String {
    let alt = if alt.trim().is_empty() { url } else { alt };
    if shown(url) {
        let alt = alt.replace(['[', ']'], "");
        format!("[![{alt}]({url})]({url})")
    } else {
        format!("[{alt} \u{2197}]({url})")
    }
}

/// Every picture's address in `body` outside code, in order, once each.
pub fn picture_urls(body: &str) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::<String>::new());
    prepare_pictures(body, false, &|u| {
        let mut f = found.borrow_mut();
        if !f.iter().any(|x| x == u) {
            f.push(u.to_string());
        }
        false
    });
    found.into_inner()
}

/// `@login`, `#12`, `!12` or `AB#12` at the start of `s`: its text, app link and length.
fn reference(s: &str) -> Option<(String, String, usize)> {
    let digits = |from: usize| -> Option<(u64, usize)> {
        let n = s[from..].bytes().take_while(u8::is_ascii_digit).count();
        let end = from + n;
        if n == 0 || s.as_bytes().get(end).is_some_and(|&c| is_word(c)) {
            return None;
        }
        Some((s[from..end].parse().ok()?, end))
    };
    if s.starts_with("AB#") {
        let (n, end) = digits(3)?;
        return Some((s[..end].into(), format!("{SCHEME}workitem/{n}"), end));
    }
    if s.starts_with('#') {
        let (n, end) = digits(1)?;
        return Some((s[..end].into(), format!("{SCHEME}ref/{n}"), end));
    }
    if s.starts_with('!') {
        let (n, end) = digits(1)?;
        return Some((s[..end].into(), format!("{SCHEME}mr/{n}"), end));
    }
    if let Some(after) = s.strip_prefix('@') {
        // GitHub logins: letters, digits and single hyphens, up to 39; teams `org/team`.
        let n = after
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'/' || *c == b'_')
            .count();
        let login = after[..n].trim_end_matches(['-', '/', '_']);
        if login.is_empty()
            || !login.as_bytes()[0].is_ascii_alphanumeric()
            || login.len() > 80
            // An email address (`a@b.c`) never reaches here: `@` there follows a word.
            || after.as_bytes().get(login.len()) == Some(&b'.')
                && after
                    .as_bytes()
                    .get(login.len() + 1)
                    .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            return None;
        }
        let end = 1 + login.len();
        return Some((
            // The `@` escaped so the Markdown parser does not read an email autolink.
            format!("\\@{login}"),
            format!("{SCHEME}user/{login}"),
            end,
        ));
    }
    None
}

/// `[text](url)` at the start of `s` (no nesting beyond one level of brackets in the text).
fn link_at(s: &str) -> Option<(&str, &str, usize)> {
    let s2 = s.strip_prefix('[')?;
    let mut depth = 0usize;
    let mut close = None;
    for (j, c) in s2.char_indices() {
        match c {
            '[' => depth += 1,
            ']' if depth == 0 => {
                close = Some(j);
                break;
            }
            ']' => depth -= 1,
            '\n' => return None,
            _ => {}
        }
    }
    let close = close?;
    let after = s2[close + 1..].strip_prefix('(')?;
    let end = after.find(')')?;
    let url = after[..end].split_whitespace().next().unwrap_or("");
    Some((&s2[..close], url, 1 + close + 2 + end + 1))
}

/// One attribute's value in an HTML tag, quoted with `"` or `'`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name) {
        let start = from + at;
        from = start + name.len();
        let before_ok = lower.as_bytes()[start - 1].is_ascii_whitespace();
        let rest = tag[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let rest = rest[1..].trim_start();
        let q = rest.chars().next()?;
        if q == '"' || q == '\'' {
            let v = &rest[1..];
            return v.find(q).map(|e| &v[..e]);
        }
    }
    None
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'/' || b == b'&' || b == b'@' || b == b'#'
}

/// Where a clicked link in a prepared body goes.
pub fn route(url: &str) -> Route {
    let Some(rest) = url.strip_prefix(SCHEME) else {
        return Route::Web(url.to_string());
    };
    let (kind, what) = rest.split_once('/').unwrap_or((rest, ""));
    let n = what.parse::<u64>();
    match (kind, n) {
        ("ref", Ok(n)) => Route::Ref(n),
        ("mr", Ok(n)) => Route::MergeRequest(n),
        ("workitem", Ok(n)) => Route::WorkItem(n),
        ("user", _) if !what.is_empty() => Route::User(what.to_string()),
        _ => Route::Web(String::new()),
    }
}

/// `https://host` of a provider page (`https://github.com/o/r/pull/1` gives
/// `https://github.com`), for a user's page; `None` for anything not `http(s)`.
pub fn web_origin(url: &str) -> Option<&str> {
    let after = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = after.find('/').unwrap_or(after.len());
    (host > 0).then(|| &url[..url.len() - after.len() + host])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert_eq!(
            web_origin("https://github.com/o/r/pull/1"),
            Some("https://github.com")
        );
        assert_eq!(web_origin("http://h.test"), Some("http://h.test"));
        assert_eq!(web_origin("git@x:o/r"), None);
    }

    #[test]
    fn references_become_app_links() {
        assert_eq!(
            prepare("Fixes #12, see !3 and AB#45 by @octo-cat."),
            "Fixes [#12](git-eze:ref/12), see [!3](git-eze:mr/3) and \
             [AB#45](git-eze:workitem/45) by [\\@octo-cat](git-eze:user/octo-cat)."
        );
        assert_eq!(route("git-eze:ref/12"), Route::Ref(12));
        assert_eq!(route("git-eze:mr/3"), Route::MergeRequest(3));
        assert_eq!(route("git-eze:workitem/45"), Route::WorkItem(45));
        assert_eq!(
            route("git-eze:user/octo-cat"),
            Route::User("octo-cat".into())
        );
        assert_eq!(
            route("https://example.com/x"),
            Route::Web("https://example.com/x".into())
        );
    }

    #[test]
    fn code_urls_links_and_emails_are_left_alone() {
        for same in [
            "`#12` and ``@a `x` ``",
            "https://github.com/o/r/pull/12#issuecomment-1",
            "[see #12](https://e.test/a#12)",
            "mail me at a@b.com or x#12y",
            "#12a and abc#3",
            "<a href=\"#12\">",
        ] {
            assert_eq!(prepare(same), same, "{same}");
        }
        let fenced = "```\n#12 @me\n```\n    #13 indented\n#14";
        assert_eq!(
            prepare(fenced),
            "```\n#12 @me\n```\n    #13 indented\n[#14](git-eze:ref/14)"
        );
    }

    #[test]
    fn pictures_become_links_never_fetched() {
        assert_eq!(
            prepare("![shot](https://e.test/a.png) ![](https://e.test/b.png)"),
            "[shot \u{2197}](https://e.test/a.png) [https://e.test/b.png \u{2197}](https://e.test/b.png)"
        );
        assert_eq!(
            prepare("<img width=\"10\" alt=\"Logo\" src=\"https://e.test/l.png\">"),
            "[Logo \u{2197}](https://e.test/l.png)"
        );
    }

    #[test]
    fn fetched_pictures_stay_pictures_linked_to_themselves() {
        let body = "![shot](https://e.test/a.png) <img alt=\"L\" src=\"https://e.test/l.png\"> \
                    `![x](https://e.test/code.png)` ![](https://e.test/a.png)";
        assert_eq!(
            picture_urls(body),
            ["https://e.test/a.png", "https://e.test/l.png"]
        );
        let out = prepare_pictures(body, true, &|u| u.ends_with("a.png"));
        assert!(out.starts_with("[![shot](https://e.test/a.png)](https://e.test/a.png) "));
        assert!(out.contains("[L \u{2197}](https://e.test/l.png)"));
        assert!(out.contains("`![x](https://e.test/code.png)`"));
    }

    #[test]
    fn a_dependabot_body_keeps_its_table() {
        let body = include_str!("../forge/github/fixtures/dependabot_body.md");
        let out = prepare(body);
        assert!(out.contains("| Package | From | To |"));
        assert!(out.contains("[#475](git-eze:ref/475)"));
        assert!(!out.contains("![")); // no picture survives
    }
}

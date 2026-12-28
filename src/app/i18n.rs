//! The words of the app's windows in the reader's language (decisions/i18n.md D1): one Fluent file
//! per language under `locales/`, English the source. [`Text`] is a word with nothing to fill in,
//! held in tables and constants by its name; [`msg!`](crate::msg) is a sentence with named slots,
//! where the language picks its own plural and word order.
//!
//! A message a translation lacks shows in English. The command line speaks English only.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::sync::{LazyLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

const ENGLISH: &str = include_str!("../../locales/en/main.ftl");

/// Every language the app speaks: its code, its own name, its file. A translation adds a line.
pub const LANGUAGES: &[(&str, &str, &str)] = &[("en", "English", ENGLISH)];

/// A made-up language for testing: English with accents and longer words, so a word that never
/// went through here, or a place with no room for a longer language, shows at a glance.
pub const PSEUDO: &str = "en-XA";

/// A word or sentence with no slots, by its name in the language files. Reads as a `&str`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Text(&'static str);

impl Text {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn id(self) -> &'static str {
        self.0
    }

    /// The words in the current language.
    pub fn get(self) -> &'static str {
        let find = |c: &'static Catalog| c.words.get(self.0).copied();
        find(current()).or_else(|| find(&BASE)).unwrap_or(self.0)
    }
}

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        self.get()
    }
}
impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        self.get()
    }
}
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.get())
    }
}
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.get(), f)
    }
}
impl From<Text> for &'static str {
    fn from(t: Text) -> Self {
        t.get()
    }
}
impl From<Text> for String {
    fn from(t: Text) -> Self {
        t.get().to_string()
    }
}
impl From<Text> for Cow<'static, str> {
    fn from(t: Text) -> Self {
        Cow::Borrowed(t.get())
    }
}
impl PartialEq<str> for Text {
    fn eq(&self, o: &str) -> bool {
        self.get() == o
    }
}
impl PartialEq<&str> for Text {
    fn eq(&self, o: &&str) -> bool {
        self.get() == *o
    }
}
impl PartialEq<Text> for str {
    fn eq(&self, o: &Text) -> bool {
        o.get() == self
    }
}
impl PartialEq<Text> for &str {
    fn eq(&self, o: &Text) -> bool {
        o.get() == *self
    }
}
impl PartialEq<Text> for String {
    fn eq(&self, o: &Text) -> bool {
        o.get() == self
    }
}

/// What fills a slot: numbers choose plurals, anything else is put in as it is written.
pub trait Slot {
    fn slot(&self) -> FluentValue<'_>;
}
macro_rules! numbers {
    ($($t:ty),*) => { $(impl Slot for $t {
        fn slot(&self) -> FluentValue<'_> { FluentValue::from(*self) }
    })* };
}
numbers!(u8, u16, u32, u64, usize, i32, i64);
impl Slot for str {
    fn slot(&self) -> FluentValue<'_> {
        FluentValue::String(Cow::Borrowed(self))
    }
}
impl Slot for String {
    fn slot(&self) -> FluentValue<'_> {
        self.as_str().slot()
    }
}
impl Slot for Text {
    fn slot(&self) -> FluentValue<'_> {
        self.get().slot()
    }
}
impl Slot for Cow<'_, str> {
    fn slot(&self) -> FluentValue<'_> {
        self.as_ref().slot()
    }
}
macro_rules! shown {
    ($($t:ty),*) => { $(impl Slot for $t {
        fn slot(&self) -> FluentValue<'_> { FluentValue::from(self.to_string()) }
    })* };
}
shown!(std::path::Display<'_>, std::io::Error);
impl<T: Slot + ?Sized> Slot for &T {
    fn slot(&self) -> FluentValue<'_> {
        (**self).slot()
    }
}

/// The message `id` with its slots filled: `msg!(<id>, n)`, `msg!(<id>, to = &name)`.
#[macro_export]
macro_rules! msg {
    ($id:literal $(, $slot:ident $(= $value:expr)?)* $(,)?) => {
        $crate::app::i18n::fill($id, &[$((
            stringify!($slot),
            $crate::app::i18n::Slot::slot($crate::msg!(@ $slot $(= $value)?)),
        )),*])
    };
    (@ $slot:ident) => { &$slot };
    (@ $slot:ident = $value:expr) => { &$value };
}

/// [`msg!`](crate::msg)'s other half.
pub fn fill(id: &str, slots: &[(&'static str, FluentValue<'_>)]) -> String {
    let args: FluentArgs = slots.iter().cloned().collect();
    current()
        .fill(id, &args)
        .or_else(|| BASE.fill(id, &args))
        .unwrap_or_else(|| id.to_string())
}

/// The English for `shown`, words of the current language with no slots; anything else as it is.
/// For a rule about what words mean (a menu item's icon), which is written once, in English.
pub fn english(shown: &str) -> &str {
    english_of(current(), shown)
}

fn english_of<'a>(c: &Catalog, shown: &'a str) -> &'a str {
    (c.named.get(shown))
        .and_then(|id| BASE.words.get(id).copied())
        .unwrap_or(shown)
}

/// One language, read.
struct Catalog {
    bundle: FluentBundle<FluentResource>,
    /// The messages without slots, ready to show.
    words: HashMap<String, &'static str>,
    /// The other way: which message says these words.
    named: HashMap<&'static str, String>,
}

impl Catalog {
    /// Reads `source`, `change` made to each stretch of words. A message that can't be read is
    /// left out, and shows in English.
    fn read(code: &str, source: &str, change: Option<fn(&str) -> Cow<str>>) -> Self {
        let resource = match FluentResource::try_new(source.to_string()) {
            Ok(r) | Err((r, _)) => r,
        };
        let plain: Vec<String> = (resource.entries())
            .filter_map(|e| match e {
                ast::Entry::Message(m) if m.value.as_ref().is_some_and(|v| !has_slot(v)) => {
                    Some(m.id.name.to_string())
                }
                _ => None,
            })
            .collect();
        let language: LanguageIdentifier = code.parse().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // The invisible marks Fluent puts round a slot would be copied with the text.
        bundle.set_use_isolating(false);
        bundle.set_transform(change);
        bundle.add_resource_overriding(resource);
        let mut c = Self {
            bundle,
            words: HashMap::new(),
            named: HashMap::new(),
        };
        let none = FluentArgs::new();
        // Languages are few and stay for the whole run, so their words are never freed.
        c.words = (plain.into_iter())
            .filter_map(|id| c.fill(&id, &none).map(|w| (id, &*w.leak())))
            .collect();
        c.named = c.words.iter().map(|(id, w)| (*w, id.clone())).collect();
        c
    }

    fn fill(&self, id: &str, args: &FluentArgs) -> Option<String> {
        let pattern = self.bundle.get_message(id)?.value()?;
        let mut errors = Vec::new();
        let text = (self.bundle).format_pattern(pattern, Some(args), &mut errors);
        errors.is_empty().then(|| text.into_owned())
    }
}

fn has_slot(p: &ast::Pattern<&str>) -> bool {
    p.elements.iter().any(|e| {
        !matches!(
            e,
            ast::PatternElement::TextElement { .. }
                | ast::PatternElement::Placeable {
                    expression: ast::Expression::Inline(
                        ast::InlineExpression::StringLiteral { .. }
                    )
                }
        )
    })
}

static BASE: LazyLock<Catalog> = LazyLock::new(|| Catalog::read("en", ENGLISH, None));
static CURRENT: RwLock<Option<&'static Catalog>> = RwLock::new(None);

fn current() -> &'static Catalog {
    (CURRENT.read().ok().and_then(|c| *c)).unwrap_or(&BASE)
}

/// The language to show for `wanted` (codes, the most wanted first): the first we have, matched
/// on the language alone when the country differs ("de-AT" takes "de"). English when none is.
pub fn choose<'a>(wanted: impl IntoIterator<Item = &'a str>) -> &'static str {
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or("").to_lowercase();
    for w in wanted {
        if w == PSEUDO {
            return PSEUDO;
        }
        let same =
            |(code, ..): &&(&str, &str, &str)| code.eq_ignore_ascii_case(&w.replace('_', "-"));
        let near = |(code, ..): &&(&str, &str, &str)| base(code) == base(w);
        let found = (LANGUAGES.iter().find(same)).or_else(|| LANGUAGES.iter().find(near));
        if let Some((code, ..)) = found {
            return code;
        }
    }
    LANGUAGES[0].0
}

/// Shows the user's language: `chosen` in the settings, else the system's.
pub fn start(chosen: Option<&str>) {
    let system: Vec<String> = match chosen {
        Some(_) => Vec::new(),
        None => sys_locale::get_locales().collect(),
    };
    set(choose(
        chosen.into_iter().chain(system.iter().map(String::as_str)),
    ));
}

/// Shows `code`, one of [`LANGUAGES`] or [`PSEUDO`], from here on.
pub fn set(code: &str) {
    let catalog: Option<Catalog> = match code {
        PSEUDO => Some(Catalog::read("en", ENGLISH, Some(pseudo))),
        _ => (LANGUAGES.iter().skip(1))
            .find(|(c, ..)| *c == code)
            .map(|(c, _, source)| Catalog::read(c, source, None)),
    };
    if let Ok(mut now) = CURRENT.write() {
        *now = catalog.map(|c| &*Box::leak(Box::new(c)));
    }
}

/// "Fetch" as "Fëétch": accented, and about a third longer.
fn pseudo(s: &str) -> Cow<'_, str> {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        let twice = match c {
            'a' => "åá",
            'e' => "ëé",
            'i' => "ï",
            'o' => "öó",
            'u' => "ü",
            'A' => "Å",
            'E' => "Ë",
            'I' => "Ï",
            'O' => "Ö",
            'U' => "Ü",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(twice);
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    /// Each message of a language file with the slots it fills, plural choices included.
    fn slots(source: &str) -> BTreeMap<String, BTreeSet<String>> {
        let parsed = fluent_syntax::parser::parse(source);
        let resource = parsed.unwrap_or_else(|(_, errors)| panic!("can't be read: {errors:?}"));
        let mut out = BTreeMap::new();
        for e in &resource.body {
            let ast::Entry::Message(m) = e else { continue };
            let mut found = BTreeSet::new();
            pattern(m.value.as_ref().expect("a value"), &mut found);
            let before = out.insert(m.id.name.to_string(), found);
            assert!(before.is_none(), "{} is there twice", m.id.name);
        }
        out
    }
    fn pattern(p: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
        for e in &p.elements {
            let ast::PatternElement::Placeable { expression } = e else {
                continue;
            };
            match expression {
                ast::Expression::Inline(i) => inline(i, out),
                ast::Expression::Select { selector, variants } => {
                    inline(selector, out);
                    variants.iter().for_each(|v| pattern(&v.value, out));
                }
            }
        }
    }
    fn inline(i: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
        match i {
            ast::InlineExpression::VariableReference { id } => {
                out.insert(id.name.to_string());
            }
            ast::InlineExpression::Placeable { expression } => match &**expression {
                ast::Expression::Inline(i) => inline(i, out),
                ast::Expression::Select { .. } => panic!("a choice inside a choice"),
            },
            _ => {}
        }
    }

    /// Every message the source names, with the slots it fills (none for a `Text`).
    fn named() -> BTreeMap<String, BTreeSet<String>> {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (file, text) in crate::ui::scan::tests::sources() {
            if file.ends_with("i18n.rs") {
                continue;
            }
            for (start, fills) in [("Text::new(", false), ("msg!(", true)] {
                for (at, _) in text.match_indices(start) {
                    let rest = text[at + start.len()..].trim_start();
                    let Some((id, rest)) = rest.strip_prefix('"').and_then(|r| r.split_once('"'))
                    else {
                        continue;
                    };
                    let slots = if fills { args(rest) } else { BTreeSet::new() };
                    if let Some(old) = out.insert(id.to_string(), slots.clone()) {
                        assert_eq!(old, slots, "{file}: {id} is filled in two ways");
                    }
                }
            }
        }
        out
    }
    /// The names before `=`, or alone, in the rest of a `msg!(...)`.
    fn args(rest: &str) -> BTreeSet<String> {
        let (mut depth, mut quoted, mut one) = (0, false, String::new());
        let mut out = BTreeSet::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' if quoted => drop(chars.next()),
                '"' => quoted = !quoted,
                _ if quoted => {}
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    out.insert(std::mem::take(&mut one));
                    continue;
                }
                _ => {}
            }
            one.push(c);
        }
        out.insert(one);
        out.iter()
            .map(|a| a.split('=').next().unwrap_or("").trim().to_string())
            .filter(|a| !a.is_empty())
            .collect()
    }

    #[test]
    fn the_source_and_the_english_file_name_the_same_messages_and_slots() {
        let (named, english) = (named(), slots(ENGLISH));
        assert!(named.len() > 1500, "the scan found {}", named.len());
        let missing: Vec<_> = named.keys().filter(|k| !english.contains_key(*k)).collect();
        let unused: Vec<_> = english.keys().filter(|k| !named.contains_key(*k)).collect();
        assert!(missing.is_empty(), "in no language file: {missing:?}");
        assert!(unused.is_empty(), "used nowhere: {unused:?}");
        // The AI notices are filled by `strings::ai_notice`.
        let by_hand = |id: &str| named[id].is_empty() && english[id].iter().eq(["who"]);
        let wrong: Vec<_> = (named.iter())
            .filter(|(id, filled)| !by_hand(id) && **filled != english[*id])
            .map(|(id, filled)| format!("{id}: filled {filled:?}, wants {:?}", english[id]))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A translation may leave words out (they show in English) but not make any up.
    #[test]
    fn a_translation_has_the_english_slots_and_no_other_message() {
        let english = slots(ENGLISH);
        for (code, _, source) in LANGUAGES.iter().skip(1) {
            for (id, found) in slots(source) {
                let own = english
                    .get(&id)
                    .unwrap_or_else(|| panic!("{code}: {id} is unknown"));
                assert!(
                    found.is_subset(own),
                    "{code}: {id} fills {found:?}, not {own:?}"
                );
            }
        }
    }

    #[test]
    fn plurals_and_order_are_the_languages_own() {
        let polish = "left =\n    { $n ->\n        [one] jeden\n        [few] { $n } pliki\n       *[many] { $n } plik\u{f3}w\n    }\nmove = do { $to } z { $from }\nbad = { $nobody }\n";
        let pl = Catalog::read("pl", polish, None);
        let fill = |id: &str, a: &[(&'static str, FluentValue<'_>)]| {
            pl.fill(id, &a.iter().cloned().collect())
        };
        let n = |n: usize| fill("left", &[("n", n.slot())]).unwrap();
        assert_eq!([n(1), n(3), n(5)], ["jeden", "3 pliki", "5 plik\u{f3}w"]);
        let args = [("from", "a".slot()), ("to", "b".slot())];
        assert_eq!(fill("move", &args).unwrap(), "do b z a");
        assert_eq!(
            fill("bad", &[]),
            None,
            "an unfilled slot falls back to English"
        );
        assert_eq!(fill("absent", &[]), None);
    }

    #[test]
    fn the_language_is_the_first_wanted_one_there_is() {
        assert_eq!(choose(["xx", "en_US.UTF-8"]), "en");
        assert_eq!(choose(["en-XA"]), PSEUDO);
        assert_eq!(choose([]), "en");
    }

    #[test]
    fn a_rule_in_english_holds_in_another_language() {
        let c = Catalog::read("de", "pull = Holen\nfetch = Abrufen\n", None);
        assert_eq!(english_of(&c, "Holen"), Text::new("pull").get());
        assert_eq!(english_of(&c, "feature/login"), "feature/login");
        assert_eq!(english("feature/login"), "feature/login");
    }

    #[test]
    fn the_test_language_changes_words_and_leaves_slots() {
        let c = Catalog::read("en", "hi = Open { $name }\nplain = Fetch\n", Some(pseudo));
        let args = [("name", "main".slot())].into_iter().collect();
        assert_eq!(c.fill("hi", &args).unwrap(), "Öpëén main");
        assert_eq!(c.words["plain"], "Fëétch");
    }
}

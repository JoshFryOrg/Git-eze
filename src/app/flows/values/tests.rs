use super::*;

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn steps() -> Vec<Step> {
    vec![
        Step::Switch {
            branch: "release/{version}".into(),
        },
        Step::Tag {
            name: "v{version}".into(),
            message: "{title}, {Not} {} {".into(),
        },
        Step::Command {
            run: vec!["{prog}".into(), "--v={version}".into(), "{env}".into()],
        },
    ]
}

#[test]
fn values_are_found_checked_and_filled_in_as_text() {
    let s = steps();
    assert_eq!(names(&s), ["version", "title", "env"]);
    let all = [("version", " 1.2 "), ("title", "T"), ("env", "live")];
    let ok = check(&s, &pairs(&all)).unwrap();
    assert_eq!(ok[0], ("version".into(), "1.2".into()));
    assert_eq!(fill("a{version}b{version}{x}{", &ok), "a1.2b1.2{x}{");
    // A value is never read again for more names.
    let nested = pairs(&[("a", "{b}"), ("b", "no")]);
    assert_eq!(fill("{a}", &nested), "{b}");
    let e = |v: &[(&str, &str)]| check(&s, &pairs(v)).unwrap_err();
    assert_eq!(e(&all[..2]), ValueError::Missing("env".into()));
    assert_eq!(e(&[("typo", "1")]), ValueError::Unknown("typo".into()));
    let odd = [("version", "1\u{202e}"), ("title", "T"), ("env", "x")];
    assert_eq!(e(&odd), ValueError::Unusable("version".into()));
}

#[test]
fn the_next_version_is_offered_for_a_tags_value() {
    let tags = vec!["v1.2.3".to_string(), "v1.2.2".to_string()];
    assert_eq!(suggestion(&steps(), "version", &tags), Some("1.2.4".into()));
    assert_eq!(suggestion(&steps(), "env", &tags), None);
    assert_eq!(suggestion(&steps(), "version", &[]), None);
}

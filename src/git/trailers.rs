//! Trailers in a commit message that the app reads: the co-authors (`Co-authored-by: Name
//! <email>`), as GitHub and git's own `interpret-trailers` write them. Pure, with tests.

/// One co-author named in a trailer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoAuthor {
    pub name: String,
    pub email: String,
}

/// Every `Co-authored-by:` line of a message, in order, each email once (any letter case of
/// the key, as git reads keys). A line without `<email>` is not a co-author.
pub fn co_authors(message: &str) -> Vec<CoAuthor> {
    let mut found: Vec<CoAuthor> = Vec::new();
    for line in message.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("co-authored-by") {
            continue;
        }
        let value = value.trim();
        let (Some(open), Some(close)) = (value.rfind('<'), value.rfind('>')) else {
            continue;
        };
        if close <= open + 1 {
            continue;
        }
        let email = value[open + 1..close].trim().to_string();
        let name = value[..open].trim().to_string();
        if email.is_empty() || found.iter().any(|c| c.email.eq_ignore_ascii_case(&email)) {
            continue;
        }
        found.push(CoAuthor {
            name: if name.is_empty() { email.clone() } else { name },
            email,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_co_author_once_in_order() {
        let m = "Fix it\n\nBody text.\n\nCo-authored-by: Alice Smith <alice@example.com>\n\
                 co-authored-by: Bob <bob@example.com>\n\
                 Co-Authored-By: Alice again <ALICE@example.com>\n\
                 Signed-off-by: Carol <carol@example.com>";
        assert_eq!(
            co_authors(m),
            vec![
                CoAuthor {
                    name: "Alice Smith".into(),
                    email: "alice@example.com".into()
                },
                CoAuthor {
                    name: "Bob".into(),
                    email: "bob@example.com".into()
                },
            ]
        );
    }

    #[test]
    fn a_line_without_an_email_is_not_a_co_author() {
        assert!(co_authors("Co-authored-by: Nobody\nCo-authored-by: Empty <>").is_empty());
        assert_eq!(
            co_authors("Co-authored-by: <solo@example.com>")[0].name,
            "solo@example.com"
        );
    }
}

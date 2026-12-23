//! Just enough YAML to read which values a CI file asks for. The file comes from a repository
//! anyone may have written, so it is read as text only (no type is guessed: `on` stays `on`) and
//! within limits: its size, how deep it nests, and how many values it holds once its aliases
//! (`*name`) are filled in, so a small file cannot unfold into a huge one.

use saphyr_parser::{Event, Parser, ScalarStyle};

/// A CI file larger than this is not read (GitHub's own limit for a workflow is 512 KB).
pub const MAX_BYTES: usize = 512 * 1024;
const MAX_DEPTH: usize = 48;
const MAX_NODES: usize = 50_000;

/// One value: text, a list, or names with values in the file's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// The text, and whether it was written bare (only a bare word can mean "nothing").
    Text(String, bool),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    /// The value of `key`, its own first, then one taken in with `<<` (GitLab's merge key).
    pub fn get(&self, key: &str) -> Option<&Node> {
        let Node::Map(pairs) = self else {
            return None;
        };
        let own = pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        own.or_else(|| {
            let from = &pairs.iter().find(|(k, _)| k == "<<")?.1;
            match from {
                Node::List(all) => all.iter().find_map(|n| n.get(key)),
                one => one.get(key),
            }
        })
    }

    /// The names with values, or none when it is not that.
    pub fn pairs(&self) -> &[(String, Node)] {
        match self {
            Node::Map(p) => p,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Node] {
        match self {
            Node::List(l) => l,
            _ => &[],
        }
    }

    /// Its text; `None` for a list, a map, or a bare `null`, `~` or nothing at all.
    pub fn text(&self) -> Option<&str> {
        match self {
            Node::Text(t, true) if matches!(t.as_str(), "" | "~" | "null" | "Null" | "NULL") => {
                None
            }
            Node::Text(t, _) => Some(t),
            _ => None,
        }
    }

    /// Whether it says yes.
    pub fn is_true(&self) -> bool {
        self.text().is_some_and(|t| t.eq_ignore_ascii_case("true"))
    }

    fn size(&self) -> usize {
        1 + match self {
            Node::Text(..) => 0,
            Node::List(l) => l.iter().map(Node::size).sum(),
            Node::Map(p) => p.iter().map(|(_, v)| 1 + v.size()).sum(),
        }
    }
}

/// A list or map still being read.
struct Open {
    node: Node,
    key: Option<String>,
    anchor: usize,
}

#[derive(Default)]
struct Loader {
    documents: Vec<Node>,
    open: Vec<Open>,
    anchors: std::collections::HashMap<usize, Node>,
    nodes: usize,
}

impl Loader {
    fn count(&mut self, n: usize) -> Result<(), String> {
        self.nodes += n;
        if self.nodes > MAX_NODES {
            return Err("it holds too many values".into());
        }
        Ok(())
    }

    fn begin(&mut self, node: Node, anchor: usize) -> Result<(), String> {
        self.count(1)?;
        if self.open.len() >= MAX_DEPTH {
            return Err("it nests too deep".into());
        }
        self.open.push(Open {
            node,
            key: None,
            anchor,
        });
        Ok(())
    }

    /// Puts a finished value where it belongs: a map's next key, its value, a list, or a document.
    fn place(&mut self, node: Node, anchor: usize) {
        if anchor > 0 {
            self.anchors.insert(anchor, node.clone());
        }
        let Some(top) = self.open.last_mut() else {
            self.documents.push(node);
            return;
        };
        match &mut top.node {
            Node::List(l) => l.push(node),
            Node::Map(p) => match top.key.take() {
                Some(k) => p.push((k, node)),
                None => {
                    top.key = Some(match node {
                        Node::Text(t, _) => t,
                        // A list or map as a key: kept, under a name nothing asks for.
                        _ => String::new(),
                    })
                }
            },
            Node::Text(..) => {}
        }
    }

    fn event(&mut self, e: Event<'_>) -> Result<(), String> {
        match e {
            Event::Scalar(t, style, anchor, _) => {
                self.count(1)?;
                let bare = style == ScalarStyle::Plain;
                self.place(Node::Text(t.into_owned(), bare), anchor);
            }
            Event::SequenceStart(anchor, _) => self.begin(Node::List(Vec::new()), anchor)?,
            Event::MappingStart(anchor, _) => self.begin(Node::Map(Vec::new()), anchor)?,
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some(done) = self.open.pop() {
                    self.place(done.node, done.anchor);
                }
            }
            Event::Alias(id) => {
                // Counted before it is copied.
                let size = self.anchors.get(&id).map_or(1, Node::size);
                self.count(size)?;
                let node = self.anchors.get(&id).cloned();
                self.place(node.unwrap_or(Node::Text(String::new(), true)), 0);
            }
            _ => {}
        }
        Ok(())
    }
}

/// The documents of a YAML file, or why it was not read (in plain words, with the line).
pub fn read(text: &str) -> Result<Vec<Node>, String> {
    if text.len() > MAX_BYTES {
        return Err("it is too large".into());
    }
    let mut l = Loader::default();
    let mut parser = Parser::new_from_str(text);
    while let Some(next) = parser.next_event() {
        let (event, at) = next.map_err(|e| format!("line {}: {}", e.marker().line(), e.info()))?;
        l.event(event)
            .map_err(|e| format!("line {}: {e}", at.start.line()))?;
    }
    Ok(l.documents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_lists_and_maps_keep_their_order_and_their_words() {
        let docs = read("on:\n  push:\n  b: [x, 'null', ~]\na: yes\n---\n- 1.10\n").unwrap();
        assert_eq!(docs.len(), 2);
        let on = docs[0].get("on").expect("`on` stays text");
        assert_eq!(on.pairs()[0].0, "push");
        assert_eq!(on.get("push").unwrap().text(), None);
        let b: Vec<_> = on
            .get("b")
            .unwrap()
            .items()
            .iter()
            .map(Node::text)
            .collect();
        assert_eq!(b, [Some("x"), Some("null"), None]);
        assert_eq!(docs[0].get("a").unwrap().text(), Some("yes"));
        assert_eq!(docs[1].items()[0].text(), Some("1.10"), "not a number");
    }

    #[test]
    fn aliases_and_merge_keys_are_filled_in() {
        let d = read("base: &b {x: 1, y: 2}\none:\n  <<: *b\n  y: 3\ntwo: {<<: [*b]}\n").unwrap();
        let one = d[0].get("one").unwrap();
        assert_eq!(one.get("x").unwrap().text(), Some("1"));
        assert_eq!(one.get("y").unwrap().text(), Some("3"), "its own wins");
        assert_eq!(d[0].get("two").unwrap().get("x").unwrap().text(), Some("1"));
    }

    #[test]
    fn a_hostile_file_is_refused_not_unfolded() {
        let mut bomb = String::from("a0: &a0 [x,x,x,x,x,x,x,x,x,x]\n");
        for i in 1..12 {
            let p = format!("*a{}", i - 1);
            let row = vec![p; 10].join(", ");
            bomb.push_str(&format!("a{i}: &a{i} [{row}]\n"));
        }
        assert!(read(&bomb).unwrap_err().contains("too many values"));
        let deep = format!("a: {}{}", "[".repeat(200), "]".repeat(200));
        assert!(read(&deep).is_err());
        assert!(read(&"a: b\n".repeat(200_000)).is_err());
        assert!(read("a: [1, 2").unwrap_err().starts_with("line "));
        assert!(read("a: *nobody\n").is_err(), "an unknown alias");
    }
}

//! The command tree as entry.nix's `meta` reports it, and what the CLI shows of it.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

use serde::Deserialize;

use crate::flags::Flag;

/// A node of `meta`: the root, a namespace or a command.
#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    /// "" for the root.
    #[serde(default)]
    pub name: String,
    pub runnable: bool,
    pub description: String,
    /// A command's opts error: building it fails with this.
    pub error: Option<String>,
    /// A command's flags; empty if it has an error.
    #[serde(default)]
    pub flags: Vec<Flag>,
    pub children: Vec<Node>,
}

/// Where argv led: the nodes walked from the root, and the words left over.
pub struct Walk<'a> {
    /// Root first; never empty.
    pub nodes: Vec<&'a Node>,
    pub rest: &'a [OsString],
}

impl Node {
    pub fn parse(json: &[u8]) -> serde_json::Result<Node> {
        serde_json::from_slice(json)
    }

    fn child(&self, word: &OsStr) -> Option<&Node> {
        self.children
            .iter()
            .find(|c| c.name.as_bytes() == word.as_bytes())
    }

    /// The longest prefix of `argv` that names nodes.
    pub fn walk<'a>(&'a self, argv: &'a [OsString]) -> Walk<'a> {
        let mut nodes = vec![self];
        for word in argv {
            let Some(child) = nodes.last().unwrap().child(word) else {
                break;
            };
            nodes.push(child);
        }

        let rest = &argv[nodes.len() - 1..];
        Walk { nodes, rest }
    }

    /// Children of the node all `words` reach, as `name<TAB>description` lines.
    /// Empty if a word names no child.
    pub fn complete(&self, words: &[OsString]) -> String {
        let walk = self.walk(words);
        if !walk.rest.is_empty() {
            return String::new();
        }

        walk.target()
            .children
            .iter()
            .map(|c| format!("{}\t{}\n", c.name, c.description))
            .collect()
    }

    /// Opts errors of every command in this subtree, pre-order.
    pub fn errors(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect_errors(&mut out);
        out
    }

    fn collect_errors<'a>(&'a self, out: &mut Vec<&'a str>) {
        out.extend(self.error.as_deref());
        for child in &self.children {
            child.collect_errors(out);
        }
    }

    /// Runnable and described descendants as paths from the root (this node is at `prefix`),
    /// sorted, with descriptions aligned two spaces after the widest path.
    pub fn listing(&self, prefix: &[String], color: Color) -> String {
        let mut rows = Vec::new();
        self.collect_rows(prefix.to_vec(), &mut rows);
        // Stable: equal paths keep tree order.
        rows.sort_by(|a, b| a.path.cmp(&b.path));

        let width = rows
            .iter()
            .map(|row| row.path.chars().count())
            .max()
            .unwrap_or(0);
        let mut out = String::new();
        for row in rows {
            out.push_str(&row.render(color));
            if !row.description.is_empty() {
                out.push_str(&" ".repeat(width - row.path.chars().count() + 2));
                out.push_str(row.description);
            }
            out.push('\n');
        }
        out
    }

    fn collect_rows<'a>(&'a self, prefix: Vec<String>, rows: &mut Vec<Row<'a>>) {
        for child in &self.children {
            let mut words = prefix.clone();
            words.push(child.name.clone());
            if child.runnable || !child.description.is_empty() {
                rows.push(Row {
                    path: words.join(" "),
                    words: words.clone(),
                    runnable: child.runnable,
                    description: &child.description,
                });
            }
            child.collect_rows(words, rows);
        }
    }
}

/// Whether output gets ANSI colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Never,
    Always,
}

const DIM: &str = "\x1b[2m";
const COMMAND: &str = "\x1b[1;36m";
const NAMESPACE: &str = "\x1b[1;34m";
const RESET: &str = "\x1b[0m";

/// A listing line.
struct Row<'a> {
    /// `words` joined by spaces.
    path: String,
    words: Vec<String>,
    runnable: bool,
    description: &'a str,
}

impl Row<'_> {
    /// The path; colored, parent words dim and the last word by kind.
    fn render(&self, color: Color) -> String {
        if color == Color::Never {
            return self.path.clone();
        }

        let (last, parents) = self.words.split_last().expect("a row has a name");
        let style = if self.runnable { COMMAND } else { NAMESPACE };
        let mut out = String::new();
        if !parents.is_empty() {
            out.push_str(&format!("{DIM}{}{RESET} ", parents.join(" ")));
        }
        out.push_str(&format!("{style}{last}{RESET}"));
        out
    }
}

impl Walk<'_> {
    pub fn target(&self) -> &Node {
        self.nodes.last().unwrap()
    }

    /// Names of the walked nodes, root excluded.
    pub fn path(&self) -> Vec<String> {
        self.nodes[1..].iter().map(|n| n.name.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(name: &str, description: &str, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            runnable: true,
            description: description.into(),
            error: None,
            flags: vec![],
            children,
        }
    }

    fn ns(name: &str, children: Vec<Node>) -> Node {
        Node {
            name: name.into(),
            runnable: false,
            description: String::new(),
            error: None,
            flags: vec![],
            children,
        }
    }

    fn words(ws: &[&str]) -> Vec<OsString> {
        ws.iter().map(OsString::from).collect()
    }

    fn sample() -> Node {
        ns(
            "",
            vec![
                cmd("greet", "say hello", vec![cmd("loud", "", vec![])]),
                ns("tools", vec![cmd("hello", "", vec![])]),
                cmd("misc", "", vec![]),
            ],
        )
    }

    #[test]
    fn parses_meta() {
        let json = br#"{"runnable":false,"description":"","error":null,"children":[
            {"name":"a","runnable":true,"description":"d","error":"bad","children":[]}]}"#;
        let root = Node::parse(json).unwrap();
        assert_eq!(root.name, "");
        assert_eq!(root.children[0].error.as_deref(), Some("bad"));
    }

    #[test]
    fn walk_stops_at_unknown_word() {
        let root = sample();
        let argv = words(&["greet", "loud", "x", "loud"]);
        let walk = root.walk(&argv);
        assert_eq!(walk.path(), ["greet", "loud"]);
        assert_eq!(walk.rest, &argv[2..]);
    }

    #[test]
    fn listing_sorts_and_aligns() {
        let root = sample();
        assert_eq!(
            root.listing(&[], Color::Never),
            "greet        say hello\ngreet loud\nmisc\ntools hello\n"
        );
        let tools = &root.children[1];
        assert_eq!(
            tools.listing(&["tools".into()], Color::Never),
            "tools hello\n"
        );
    }

    #[test]
    fn listing_shows_described_namespaces() {
        let mut root = sample();
        root.children[1].description = "tool box".into();
        assert_eq!(
            root.listing(&[], Color::Never),
            "greet        say hello\ngreet loud\nmisc\ntools        tool box\ntools hello\n"
        );
    }

    /// Parent words dim; a command bold cyan, a namespace bold blue. Padding
    /// as without color.
    #[test]
    fn listing_colors() {
        let mut root = sample();
        root.children[1].description = "tool box".into();
        let colored = root.listing(&[], Color::Always);
        assert_eq!(
            colored.lines().take(4).collect::<Vec<_>>(),
            [
                "\x1b[1;36mgreet\x1b[0m        say hello",
                "\x1b[2mgreet\x1b[0m \x1b[1;36mloud\x1b[0m",
                "\x1b[1;36mmisc\x1b[0m",
                "\x1b[1;34mtools\x1b[0m        tool box",
            ]
        );
        let plain = colored
            .replace("\x1b[1;36m", "")
            .replace("\x1b[1;34m", "")
            .replace("\x1b[2m", "")
            .replace("\x1b[0m", "");
        assert_eq!(plain, root.listing(&[], Color::Never));
    }

    #[test]
    fn listing_width_counts_chars() {
        let root = ns("", vec![cmd("é", "x", vec![]), cmd("ab", "y", vec![])]);
        assert_eq!(root.listing(&[], Color::Never), "ab  y\né   x\n");
    }

    #[test]
    fn complete_lists_children_or_nothing() {
        let root = sample();
        assert_eq!(root.complete(&[]), "greet\tsay hello\ntools\t\nmisc\t\n");
        assert_eq!(root.complete(&words(&["greet"])), "loud\t\n");
        assert_eq!(root.complete(&words(&["nope"])), "");
    }

    #[test]
    fn errors_are_preorder() {
        let mut root = sample();
        root.children[0].error = Some("greet".into());
        root.children[0].children[0].error = Some("loud".into());
        root.children[2].error = Some("misc".into());
        assert_eq!(root.errors(), ["greet", "loud", "misc"]);
    }
}

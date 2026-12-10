//! Expected CLI behaviour for a tree.

use crate::tree::{Broken, Kind, Node, Wrapper};

pub const EXIT_USAGE: i32 = 2;
/// nargs failed (eval, build, setup) before running the command.
pub const EXIT_NARGS: i32 = 125;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The command ran: its stdout.
    Ran(Vec<u8>),
    /// The command's text throws: exit 125.
    Broken,
    /// The commands under a namespace, as printed by `dev`.
    Listed(String),
    /// A word named no child: exit 2, this message and listing on stderr.
    Unknown(String),
}

/// Longest prefix of argv that names nodes, as the nodes walked from the root.
fn walk<'a>(root: &'a Node, argv: &[String]) -> Vec<&'a Node> {
    let mut nodes = vec![root];
    for word in argv {
        let Some(child) = nodes.last().unwrap().child(word) else {
            break;
        };
        nodes.push(child);
    }
    nodes
}

pub fn resolve(name: &str, root: &Node, argv: &[String]) -> Outcome {
    let nodes = walk(root, argv);
    let consumed = nodes.len() - 1;
    let node = nodes[consumed];
    let prefix = &argv[..consumed];

    if let Kind::Command { broken, arg, .. } = &node.kind {
        let chain = chain(&nodes);
        if *broken == Broken::Yes || chain.iter().any(|w| w.1 == Wrapper::Throws) {
            return Outcome::Broken;
        }
        return Outcome::Ran(run_output(&chain, node.id, arg, &argv[consumed..]));
    }

    let listing = listing(node, prefix);
    let Some(word) = argv.get(consumed) else {
        return Outcome::Listed(listing);
    };

    let mut words = prefix.to_vec();
    words.push(word.clone());
    Outcome::Unknown(format!(
        "{name}: unknown command: {}\n{listing}",
        words.join(" ")
    ))
}

/// Wrappers a command runs under, outermost first, as (node id, wrapper).
/// Only `Extend` calls the enclosing one; the others start a new chain.
fn chain(nodes: &[&Node]) -> Vec<(usize, Wrapper)> {
    let mut chain = Vec::new();
    for node in nodes {
        match node.wrapper {
            Some(Wrapper::Extend) => chain.push((node.id, Wrapper::Extend)),
            Some(w) => chain = vec![(node.id, w)],
            None => {}
        }
    }
    chain
}

/// Each wrapper's tag and the command's `args.v`, then the command's id and its args.
fn run_output(chain: &[(usize, Wrapper)], id: usize, arg: &str, args: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut field = |s: String| {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    };
    for (wrapper_id, _) in chain {
        field(format!("wrap {wrapper_id}"));
        field(arg.to_string());
    }
    field(format!("cmd {id}"));
    for arg in args {
        field(arg.clone());
    }
    out
}

/// Runnable descendants as `path  description`, sorted, descriptions aligned.
fn listing(node: &Node, prefix: &[String]) -> String {
    let mut rows = Vec::new();
    commands(node, prefix.to_vec(), &mut rows);
    // Stable, by path only, like jq sort_by(.path).
    rows.sort_by(|a, b| a.0.cmp(&b.0));

    let width = rows
        .iter()
        .map(|(p, _)| p.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for (path, description) in rows {
        out.push_str(&path);
        if !description.is_empty() {
            out.push_str(&" ".repeat(width - path.chars().count() + 2));
            out.push_str(&description);
        }
        out.push('\n');
    }
    out
}

fn commands(node: &Node, path: Vec<String>, rows: &mut Vec<(String, String)>) {
    for (key, child) in node.kids() {
        let mut path = path.clone();
        path.push(key.clone());
        if let Kind::Command { description, .. } = &child.kind {
            rows.push((path.join(" "), description.clone()));
        }
        commands(child, path, rows);
    }
}

/// `dev __complete words...`: children of the node all words reach, as `key<TAB>description`.
pub fn complete(root: &Node, words: &[String]) -> String {
    let nodes = walk(root, words);
    if nodes.len() - 1 < words.len() {
        return String::new();
    }

    let mut out = String::new();
    for (key, child) in nodes.last().unwrap().kids() {
        let description = match &child.kind {
            Kind::Command { description, .. } => description.as_str(),
            Kind::Namespace => "",
        };
        out.push_str(&format!("{key}\t{description}\n"));
    }
    out
}

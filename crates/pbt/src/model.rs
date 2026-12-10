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
    /// The commands under a namespace, as printed by `dev`; or help.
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

    if let Kind::Command {
        description,
        broken,
        arg,
        ..
    } = &node.kind
    {
        // Help needs no build: broken or not.
        let rest = &argv[consumed..];
        if rest.iter().take_while(|w| *w != "--").any(|w| is_help(w)) {
            return Outcome::Listed(command_help(name, description, node, prefix));
        }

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
    if is_help(word) {
        return Outcome::Listed(match node.description() {
            "" => listing,
            d => format!("{d}\n\n{listing}"),
        });
    }

    let mut words = prefix.to_vec();
    words.push(word.clone());
    Outcome::Unknown(format!(
        "{name}: unknown command: {}\n{listing}",
        words.join(" ")
    ))
}

fn is_help(word: &str) -> bool {
    word == "-h" || word == "--help"
}

/// A flagless command's help: description, usage, subcommands.
fn command_help(name: &str, description: &str, node: &Node, prefix: &[String]) -> String {
    let mut out = String::new();
    if !description.is_empty() {
        out.push_str(&format!("{description}\n\n"));
    }
    let words: Vec<&str> = std::iter::once(name)
        .chain(prefix.iter().map(String::as_str))
        .collect();
    out.push_str(&format!(
        "Usage: {} [ARGS]...\n\nOptions:\n  -h, --help  Print help\n",
        words.join(" ")
    ));

    let listing = listing(node, prefix);
    if !listing.is_empty() {
        out.push_str(&format!("\nCommands:\n{listing}"));
    }
    out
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

/// Runnable and described descendants as `path  description`, sorted, descriptions aligned.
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
        if child.is_command() || !child.description().is_empty() {
            rows.push((path.join(" "), child.description().to_string()));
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
        out.push_str(&format!("{key}\t{}\n", child.description()));
    }
    out
}

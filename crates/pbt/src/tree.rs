//! Command trees and their generators.

use std::collections::BTreeMap;

use hegel::TestCase;
use hegel::generators::{self as gs, Generator};

const MAX_DEPTH: usize = 3;
const MAX_CHILDREN: usize = 4;
const MAX_TEXT: usize = 4;

/// Keys nargs reserves inside a node; never children.
pub const RESERVED: &[&str] = &[
    "_nargs",
    "_nargsNamespace",
    "_wrapper",
    "_drv",
    "_description",
];

/// Names Nix gives meaning to in a derivation or attrset; a child so named
/// must not change how its parent builds or serializes.
const NIX_KEYS: &[&str] = &[
    "type",
    "outPath",
    "drvPath",
    "outputs",
    "out",
    "meta",
    "name",
    "all",
    "__toString",
    "__functor",
    "__ignoreNulls",
];

/// Hostile child names: nargs's own, CLI words, punctuation, unicode.
/// `_nargs` and `_wrapper` are left out: a node there is a user error, not a child.
const SPECIAL_KEYS: &[&str] = &[
    "_drv",
    "children",
    "runnable",
    "description",
    "__complete",
    "__completions",
    "",
    "-h",
    "--",
    "a b",
    "a.b",
    "a\"b",
    "a\\b",
    "${x}",
    "'",
    "\u{e9}",
    "\u{1f600}",
    "a\nb",
    "a\tb",
];

/// Characters for free-form names and descriptions. Nix strings cannot hold NUL.
const ALPHABET: &str = "ab .-_\"\\${}'\n\t\u{e9}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrapper {
    /// Runs inside the enclosing scope's wrapper via `parent`.
    Extend,
    /// Replaces the enclosing scope's wrapper.
    Override,
    /// `throw`s when called; never calls `parent`.
    Throws,
}

const WRAPPERS: [Wrapper; 3] = [Wrapper::Extend, Wrapper::Override, Wrapper::Throws];

/// Command names the store rejects as derivation names.
const SPECIAL_NAMES: &[&str] = &["", ".hidden", "a b", "a/b", "\u{e9}", "-", "a\nb"];

#[derive(Debug, Clone)]
pub enum Kind {
    /// `name` is the first arg to `command`; `arg` is its `opts.args.v`, shown by wrappers.
    Command {
        name: String,
        description: String,
        arg: String,
        broken: Broken,
    },
    /// `description` is its `_description`.
    Namespace { description: String },
}

/// Whether a command's text throws when forced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    Yes,
    No,
}

#[derive(Debug, Clone)]
pub struct Node {
    /// Unique within a tree; names the command and its wrapper in output.
    pub id: usize,
    pub kind: Kind,
    pub wrapper: Option<Wrapper>,
    pub children: BTreeMap<String, Node>,
}

impl Node {
    pub fn is_command(&self) -> bool {
        matches!(self.kind, Kind::Command { .. })
    }

    pub fn description(&self) -> &str {
        match &self.kind {
            Kind::Command { description, .. } | Kind::Namespace { description } => description,
        }
    }

    /// A child the CLI can reach: reserved keys are not children.
    pub fn child(&self, key: &str) -> Option<&Node> {
        if RESERVED.contains(&key) {
            return None;
        }
        self.children.get(key)
    }

    /// Reachable children in attr order.
    pub fn kids(&self) -> impl Iterator<Item = (&String, &Node)> {
        self.children
            .iter()
            .filter(|(k, _)| !RESERVED.contains(&k.as_str()))
    }

    fn number(&mut self, next: &mut usize) {
        self.id = *next;
        *next += 1;
        for child in self.children.values_mut() {
            child.number(next);
        }
    }
}

pub fn text() -> impl Generator<String> {
    gs::text().alphabet(ALPHABET).max_size(MAX_TEXT)
}

pub fn key() -> impl Generator<String> {
    hegel::one_of!(
        gs::sampled_from(NIX_KEYS).map(|k| k.to_string()),
        gs::sampled_from(SPECIAL_KEYS).map(|k| k.to_string()),
        text(),
    )
}

#[hegel::composite]
fn node(tc: &TestCase, depth: usize) -> Node {
    let kind = if tc.draw(gs::booleans()) {
        let name = tc.draw(hegel::one_of!(
            gs::sampled_from(SPECIAL_NAMES).map(|n| n.to_string()),
            gs::from_regex("[a-z][a-z0-9-]{0,5}").fullmatch(true),
        ));
        let description = tc.draw(text());
        let arg = tc.draw(text());
        let broken = if tc.draw(gs::weighted_booleans(0.2)) {
            Broken::Yes
        } else {
            Broken::No
        };
        Kind::Command {
            name,
            description,
            arg,
            broken,
        }
    } else {
        Kind::Namespace {
            description: tc.draw(text()),
        }
    };

    let wrapper = tc.draw(gs::optional(gs::sampled_from(&WRAPPERS[..])));
    let children = children(tc, depth);
    Node {
        id: 0,
        kind,
        wrapper,
        children,
    }
}

fn children(tc: &TestCase, depth: usize) -> BTreeMap<String, Node> {
    let mut children = BTreeMap::new();
    if depth == 0 {
        return children;
    }

    let count = tc.draw(gs::integers::<usize>().max_value(MAX_CHILDREN));
    for _ in 0..count {
        let key = tc.draw(key());
        let child = tc.draw(node(depth - 1));
        children.insert(key, child);
    }
    children
}

/// The root is a plain attrset of nodes, optionally wrapped.
#[hegel::composite]
pub fn tree(tc: &TestCase) -> Node {
    let wrapper = tc.draw(gs::optional(gs::sampled_from(&WRAPPERS[..])));
    let children = children(tc, MAX_DEPTH);
    let mut root = Node {
        id: 0,
        kind: Kind::Namespace {
            description: tc.draw(text()),
        },
        wrapper,
        children,
    };
    root.number(&mut 0);
    root
}

/// Argv that often walks into the tree: a path of reachable keys, then free words.
#[hegel::composite]
pub fn argv(tc: &TestCase, root: Node) -> Vec<String> {
    let mut words = Vec::new();
    let mut node = &root;
    while tc.draw(gs::weighted_booleans(0.8)) {
        let keys: Vec<String> = node.kids().map(|(k, _)| k.clone()).collect();
        if keys.is_empty() {
            break;
        }
        let key = tc.draw(gs::sampled_from(keys));
        node = node.child(&key).expect("drawn from kids");
        words.push(key);
    }

    let extra = tc.draw(
        gs::vecs(hegel::one_of!(
            key(),
            gs::text().exclude_characters("\0").max_size(MAX_TEXT)
        ))
        .max_size(3),
    );
    words.extend(extra);
    words
}

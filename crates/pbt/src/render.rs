//! Renders a tree as a `commands.nix`.
//!
//! A command prints `cmd <id>` then each arg; a wrapper prints `wrap <id>` then the
//! command's `args.v`. All NUL-terminated.

use crate::tree::{Broken, Kind, Node, Wrapper};

pub fn commands_nix(root: &Node) -> String {
    format!("{{ command, namespace, pkgs, ... }}:\n{}\n", attrs(root))
}

/// A Nix double-quoted string literal.
pub fn string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn attrs(node: &Node) -> String {
    let mut out = String::from("{\n");
    if let Kind::Namespace { description } = &node.kind {
        out.push_str(&format!("  _description = {};\n", string(description)));
    }
    if let Some(wrapper) = node.wrapper {
        out.push_str(&format!("  _wrapper = {};\n", wrapper_fn(wrapper, node.id)));
    }
    for (key, child) in &node.children {
        out.push_str(&format!("  {} = {};\n", string(key), expr(child)));
    }
    out.push('}');
    out
}

fn expr(node: &Node) -> String {
    let Kind::Command {
        name,
        description,
        arg,
        broken,
    } = &node.kind
    else {
        return format!("namespace {}", attrs(node));
    };

    let text = match broken {
        Broken::Yes => format!("(throw \"broken {}\")", node.id),
        Broken::No => format!(
            "''printf 'cmd {}\\0'; for a; do printf '%s\\0' \"$a\"; done''",
            node.id
        ),
    };
    format!(
        "command {} {{ description = {}; args.v = {}; }} {} // {}",
        string(name),
        string(description),
        string(arg),
        text,
        attrs(node)
    )
}

fn wrapper_fn(wrapper: Wrapper, id: usize) -> String {
    let body = format!(
        "''printf 'wrap {id}\\0%s\\0' ${{pkgs.lib.escapeShellArg args.v}}; exec ${{script}} \"$@\"''"
    );
    match wrapper {
        Wrapper::Extend => format!("{{ script, args, parent, ... }}: parent {body}"),
        Wrapper::Override => format!("{{ script, args, ... }}: {body}"),
        Wrapper::Throws => format!("_: throw \"wrapper {id}\""),
    }
}

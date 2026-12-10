//! Flags end to end: a random flag spec and argv, rendered as one command
//! under two wrappers, against a model of what each script layer sees.
//!
//! Each layer prints `<layer>\0`, then per flag `flag <name>\0` and its
//! values, NUL-terminated; the command then prints `pos\0` and the positionals.

use hegel::TestCase;
use hegel::generators::{self as gs, Generator};

use crate::render::string;

/// Flag names: hyphens, digits, a leading digit.
const NAMES: &[&str] = &["a", "b-c", "x1", "2nd", "long-flag-name"];
const SHORTS: &[char] = &['a', 'B', 'x', '2', 'L'];

/// Script layers, outermost first: the root wrapper runs in the command's
/// outer script, the namespace wrapper in its own script, then the text.
const LAYERS: [&str; 3] = ["root", "ns", "cmd"];

/// Characters for values: quoting and expansion hazards.
const ALPHABET: &str = "ab -=\"'\\$`{}()*;&|\n\t\u{e9}";

#[derive(Debug, Clone)]
pub enum Kind {
    String { default: Option<String> },
    Bool,
    List { default: Vec<String> },
}

#[derive(Debug, Clone)]
pub struct Flag {
    pub name: &'static str,
    pub short: Option<char>,
    pub kind: Kind,
}

/// A flag occurrence, or a positional.
#[derive(Debug, Clone)]
pub enum Word {
    /// Index into the flags; None for a bool.
    Flag(usize, Option<String>, Style),
    Positional(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Long,
    LongEq,
    Short,
    ShortAttached,
}

const STYLES: [Style; 4] = [
    Style::Long,
    Style::LongEq,
    Style::Short,
    Style::ShortAttached,
];

#[derive(Debug, Clone)]
pub struct Case {
    pub flags: Vec<Flag>,
    pub words: Vec<Word>,
    /// After `--`: anything, flags included.
    pub rest: Vec<String>,
}

/// Flag values: empty, hostile, may start with `-` (the flag takes the next word).
fn value() -> impl Generator<String> {
    gs::text().alphabet(ALPHABET).max_size(4)
}

/// Positionals never start with `-`: that reads as a flag.
fn positional() -> impl Generator<String> {
    value().filter(|s: &String| !s.starts_with('-'))
}

#[hegel::composite]
fn kind(tc: &TestCase) -> Kind {
    match tc.draw(gs::sampled_from(&[0u8, 1, 2][..])) {
        0 => Kind::String {
            default: tc.draw(gs::optional(value())),
        },
        1 => Kind::Bool,
        _ => Kind::List {
            default: tc.draw(gs::vecs(value()).max_size(2)),
        },
    }
}

#[hegel::composite]
pub fn case(tc: &TestCase) -> Case {
    let count = tc.draw(gs::integers::<usize>().min_value(1).max_value(NAMES.len()));
    let flags: Vec<Flag> = (0..count)
        .map(|i| Flag {
            name: NAMES[i],
            short: tc.draw(gs::booleans()).then_some(SHORTS[i]),
            kind: tc.draw(kind()),
        })
        .collect();

    let mut words = Vec::new();
    for _ in 0..tc.draw(gs::integers::<usize>().max_value(5)) {
        if tc.draw(gs::booleans()) {
            words.push(Word::Positional(tc.draw(positional())));
            continue;
        }

        let i = tc.draw(gs::integers::<usize>().max_value(count - 1));
        let value = match flags[i].kind {
            Kind::Bool => None,
            _ => Some(tc.draw(value())),
        };
        words.push(Word::Flag(i, value, tc.draw(gs::sampled_from(&STYLES[..]))));
    }

    let rest = tc.draw(gs::vecs(gs::text().alphabet(ALPHABET).max_size(3)).max_size(2));
    Case { flags, words, rest }
}

impl Case {
    /// `dev ns cmd ...`.
    pub fn argv(&self) -> Vec<String> {
        let mut argv = vec!["ns".to_string(), "cmd".to_string()];
        for word in &self.words {
            match word {
                Word::Positional(p) => argv.push(p.clone()),
                Word::Flag(i, v, style) => {
                    argv.extend(render_flag(&self.flags[*i], v.as_deref(), *style))
                }
            }
        }
        if !self.rest.is_empty() {
            argv.push("--".into());
            argv.extend(self.rest.iter().cloned());
        }
        argv
    }

    pub fn commands_nix(&self) -> String {
        let mut specs = String::new();
        for flag in &self.flags {
            specs.push_str(&format!("{} = {};\n", string(flag.name), spec(flag)));
        }
        let wrapper = |layer: &str| {
            format!(
                "''printf '{layer}\\0'\n{}exec ${{script}} \"$@\"\n''",
                self.print_values()
            )
        };

        format!(
            "{{ command, namespace, ... }}: {{\n\
             _wrapper = {{ script, flags, ... }}: {};\n\
             ns = namespace {{\n\
             _wrapper = {{ script, flags, parent, ... }}: parent {};\n\
             cmd = command \"cmd\" {{ flags = {{\n{specs}}}; }} ({{ flags, ... }}: ''\n\
             printf 'cmd\\0'\n{}printf 'pos\\0'; for a; do printf '%s\\0' \"$a\"; done\n'');\n\
             }};\n}}\n",
            wrapper(LAYERS[0]),
            wrapper(LAYERS[1]),
            self.print_values(),
        )
    }

    /// Bash printing every flag's values, inside a `''` string.
    fn print_values(&self) -> String {
        self.flags
            .iter()
            .map(|f| {
                format!(
                    "printf 'flag {}\\0'; for v in ${{flags.{}}}; do printf '%s\\0' \"$v\"; done\n",
                    f.name,
                    string(f.name)
                )
            })
            .collect()
    }

    /// The model: what each layer prints.
    pub fn expected(&self) -> Vec<u8> {
        let mut values: Vec<Vec<String>> = self
            .flags
            .iter()
            .map(|f| match &f.kind {
                Kind::String { default } => vec![default.clone().unwrap_or_default()],
                Kind::Bool => vec!["false".into()],
                Kind::List { default } => default.clone(),
            })
            .collect();
        let mut given_list = vec![false; self.flags.len()];
        let mut positionals = Vec::new();

        for word in &self.words {
            match word {
                Word::Positional(p) => positionals.push(p.clone()),
                Word::Flag(i, v, _) => match (&self.flags[*i].kind, v) {
                    // The last string wins.
                    (Kind::String { .. }, Some(v)) => values[*i] = vec![v.clone()],
                    (Kind::Bool, _) => values[*i] = vec!["true".into()],
                    // Given items replace the default.
                    (Kind::List { .. }, Some(v)) => {
                        if !given_list[*i] {
                            values[*i].clear();
                            given_list[*i] = true;
                        }
                        values[*i].push(v.clone());
                    }
                    _ => unreachable!("value-less non-bool flag"),
                },
            }
        }
        positionals.extend(self.rest.iter().cloned());

        let mut out = Vec::new();
        let mut field = |s: &str| {
            out.extend_from_slice(s.as_bytes());
            out.push(0);
        };
        for layer in LAYERS {
            field(layer);
            for (flag, vals) in self.flags.iter().zip(&values) {
                field(&format!("flag {}", flag.name));
                vals.iter().for_each(|v| field(v));
            }
        }
        field("pos");
        positionals.iter().for_each(|p| field(p));
        out
    }
}

fn spec(flag: &Flag) -> String {
    let short = flag
        .short
        .map(|s| format!("short = {}; ", string(&s.to_string())))
        .unwrap_or_default();
    let rest = match &flag.kind {
        Kind::String { default: None } => String::new(),
        Kind::String { default: Some(d) } => format!("default = {};", string(d)),
        Kind::Bool => "type = \"bool\";".into(),
        Kind::List { default } => {
            let items: Vec<String> = default.iter().map(|d| string(d)).collect();
            format!("type = \"list\"; default = [ {} ];", items.join(" "))
        }
    };
    format!("{{ {short}{rest} }}")
}

/// Argv words for one occurrence. A short flag's attached value may not be
/// empty (`-x` alone) or start with `=` (clap reads `-x=v` as `v`).
fn render_flag(flag: &Flag, value: Option<&str>, style: Style) -> Vec<String> {
    let long = format!("--{}", flag.name);
    let Some(short) = flag.short.map(|s| format!("-{s}")) else {
        return match (value, style) {
            (Some(v), Style::LongEq) => vec![format!("{long}={v}")],
            (Some(v), _) => vec![long, v.into()],
            (None, _) => vec![long],
        };
    };

    match (value, style) {
        (None, Style::Long | Style::LongEq) => vec![long],
        (None, _) => vec![short],
        (Some(v), Style::Long) => vec![long, v.into()],
        (Some(v), Style::LongEq) => vec![format!("{long}={v}")],
        (Some(v), Style::ShortAttached) if !v.is_empty() && !v.starts_with('=') => {
            vec![format!("{short}{v}")]
        }
        (Some(v), _) => vec![short, v.into()],
    }
}

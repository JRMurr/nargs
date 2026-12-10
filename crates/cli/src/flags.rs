//! A command's declared flags: parsing argv against them, and the shell code
//! that hands the values to the command's scripts.
//!
//! The spec comes from tree.nix, which also names the shell variables: this
//! module never derives a variable name.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;

use clap::{Arg, ArgAction, value_parser};
use serde::Deserialize;

/// Positionals' arg id; flag names never start with `_`.
const POSITIONALS: &str = "__args";

#[derive(Debug, Clone, Deserialize)]
pub struct Spec {
    /// The command's name, for usage and errors.
    pub name: String,
    pub flags: Vec<Flag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Flag {
    /// `--long`.
    pub long: String,
    pub short: Option<char>,
    #[serde(flatten)]
    pub kind: Kind,
    /// Shell variable the value lands in.
    pub var: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    /// `--flag value`; the last one wins.
    String { default: Option<String> },
    /// `--flag`; true if given.
    Bool,
    /// `--flag value`, repeatable. A bash array can't be exported, so the
    /// values travel in `transport` as quoted words.
    List {
        default: Vec<String>,
        transport: String,
    },
}

/// A flag's value after parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    String(OsString),
    Bool(bool),
    List(Vec<OsString>),
}

#[derive(Debug)]
pub struct Parsed {
    /// One per declared flag, in spec order.
    pub values: Vec<Value>,
    pub positionals: Vec<OsString>,
}

impl Spec {
    pub fn parse_json(json: &[u8]) -> serde_json::Result<Spec> {
        serde_json::from_slice(json)
    }

    /// Flags anywhere in `args` (GNU style); `--` ends them.
    pub fn parse(&self, args: &[OsString]) -> Result<Parsed, clap::Error> {
        let mut command = clap::Command::new(self.name.clone())
            .no_binary_name(true)
            .disable_help_flag(true)
            .disable_version_flag(true)
            .args_override_self(true)
            .arg(
                Arg::new(POSITIONALS)
                    .value_name("ARGS")
                    .num_args(0..)
                    .action(ArgAction::Append)
                    .value_parser(value_parser!(OsString)),
            );
        for flag in &self.flags {
            command = command.arg(flag.arg());
        }

        let mut matches = command.try_get_matches_from(args)?;
        let values = self.flags.iter().map(|f| f.value(&mut matches)).collect();
        let positionals = matches
            .remove_many::<OsString>(POSITIONALS)
            .map(Iterator::collect)
            .unwrap_or_default();
        Ok(Parsed {
            values,
            positionals,
        })
    }

    /// Bash that exports each flag's value and sets `$@` to the positionals.
    pub fn shell(&self, parsed: &Parsed) -> Vec<u8> {
        let mut out = Vec::new();
        for (flag, value) in self.flags.iter().zip(&parsed.values) {
            let (var, word) = match (&flag.kind, value) {
                (Kind::List { transport, .. }, Value::List(items)) => {
                    (transport, quote(&words(items)))
                }
                (_, Value::String(s)) => (&flag.var, quote(s.as_bytes())),
                (_, Value::Bool(b)) => (&flag.var, b.to_string().into_bytes()),
                (_, Value::List(_)) => unreachable!("list value for a non-list flag"),
            };
            out.extend_from_slice(format!("export {var}=").as_bytes());
            out.extend_from_slice(&word);
            out.push(b'\n');
        }

        out.extend_from_slice(b"set --");
        for arg in &parsed.positionals {
            out.push(b' ');
            out.extend_from_slice(&quote(arg.as_bytes()));
        }
        out.push(b'\n');
        out
    }
}

impl Flag {
    fn arg(&self) -> Arg {
        let mut arg = Arg::new(self.long.clone()).long(self.long.clone());
        if let Some(short) = self.short {
            arg = arg.short(short);
        }

        match &self.kind {
            Kind::Bool => arg.action(ArgAction::SetTrue),
            Kind::String { default } => {
                let arg = arg
                    .action(ArgAction::Set)
                    .value_parser(value_parser!(OsString));
                match default {
                    Some(d) => arg.default_value(d.clone()),
                    None => arg,
                }
            }
            Kind::List { default, .. } => arg
                .action(ArgAction::Append)
                .value_parser(value_parser!(OsString))
                .default_values(default.clone()),
        }
    }

    fn value(&self, matches: &mut clap::ArgMatches) -> Value {
        match &self.kind {
            Kind::Bool => Value::Bool(matches.get_flag(&self.long)),
            Kind::String { .. } => Value::String(
                matches
                    .remove_one::<OsString>(&self.long)
                    .unwrap_or_default(),
            ),
            Kind::List { .. } => Value::List(
                matches
                    .remove_many::<OsString>(&self.long)
                    .map(Iterator::collect)
                    .unwrap_or_default(),
            ),
        }
    }
}

/// Quoted words, space separated: `eval "array=($words)"` rebuilds the list.
fn words(items: &[OsString]) -> Vec<u8> {
    let quoted: Vec<Vec<u8>> = items.iter().map(|i| quote(i.as_bytes())).collect();
    quoted.join(&b' ')
}

/// `bytes` as one single-quoted shell word.
pub fn quote(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![b'\''];
    for &b in bytes {
        if b == b'\'' {
            out.extend_from_slice(b"'\\''");
        } else {
            out.push(b);
        }
    }
    out.push(b'\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use hegel::TestCase;
    use hegel::generators::{self as gs, Generator};
    use std::os::unix::ffi::OsStringExt;
    use std::process::Command;

    fn spec(flags: Vec<Flag>) -> Spec {
        Spec {
            name: "deploy".into(),
            flags,
        }
    }

    fn flag(long: &str, short: Option<char>, kind: Kind) -> Flag {
        Flag {
            long: long.into(),
            short,
            var: format!("__nargs_flag_{}", long.replace('-', "_")),
            kind,
        }
    }

    fn os(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    fn deploy() -> Spec {
        spec(vec![
            flag(
                "env",
                Some('e'),
                Kind::String {
                    default: Some("staging".into()),
                },
            ),
            flag("dry-run", Some('n'), Kind::Bool),
            flag(
                "tag",
                None,
                Kind::List {
                    default: vec![],
                    transport: "__nargs_list_tag".into(),
                },
            ),
        ])
    }

    #[test]
    fn parses_gnu_style() {
        let parsed = deploy()
            .parse(&os(&[
                "web", "-ne", "prod", "--tag=a", "x", "--tag", "b", "--", "--env",
            ]))
            .unwrap();
        assert_eq!(
            parsed.values,
            [
                Value::String("prod".into()),
                Value::Bool(true),
                Value::List(os(&["a", "b"])),
            ]
        );
        assert_eq!(parsed.positionals, os(&["web", "x", "--env"]));
    }

    #[test]
    fn defaults_apply() {
        let parsed = deploy().parse(&[]).unwrap();
        assert_eq!(
            parsed.values,
            [
                Value::String("staging".into()),
                Value::Bool(false),
                Value::List(vec![]),
            ]
        );
    }

    #[test]
    fn last_string_wins() {
        let parsed = deploy().parse(&os(&["--env", "a", "-e", "b"])).unwrap();
        assert_eq!(parsed.values[0], Value::String("b".into()));
    }

    #[test]
    fn rejects_unknown_and_missing_value() {
        for args in [&["--nope"][..], &["--env"], &["-h"]] {
            let err = deploy().parse(&os(args)).unwrap_err();
            assert_eq!(err.exit_code(), 2, "{args:?}");
        }
    }

    #[test]
    fn shell_exports_and_sets_positionals() {
        let spec = deploy();
        let parsed = spec.parse(&os(&["-n", "--tag", "x", "a b"])).unwrap();
        let shell = String::from_utf8(spec.shell(&parsed)).unwrap();
        assert_eq!(
            shell,
            "export __nargs_flag_env='staging'\n\
             export __nargs_flag_dry_run=true\n\
             export __nargs_list_tag=''\\''x'\\'''\n\
             set -- 'a b'\n"
        );
    }

    const NAMES: [&str; 4] = ["env", "dry-run", "tag", "v2"];
    const SHORTS: [char; 4] = ['e', 'n', 't', 'V'];

    /// How one occurrence of a flag is written.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Style {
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

    /// What a test case intends a flag to receive.
    #[derive(Debug, Clone)]
    enum Intent {
        String {
            default: Option<String>,
            given: Vec<String>,
        },
        Bool {
            times: usize,
        },
        List {
            default: Vec<String>,
            given: Vec<String>,
        },
    }

    impl Intent {
        fn kind(&self, var: &str) -> Kind {
            match self {
                Intent::String { default, .. } => Kind::String {
                    default: default.clone(),
                },
                Intent::Bool { .. } => Kind::Bool,
                Intent::List { default, .. } => Kind::List {
                    default: default.clone(),
                    transport: format!("{var}_list"),
                },
            }
        }

        /// The model: last string wins, else its default; given list items replace the default.
        fn expected(&self) -> Value {
            match self {
                Intent::String { default, given } => Value::String(
                    given
                        .last()
                        .or(default.as_ref())
                        .cloned()
                        .unwrap_or_default()
                        .into(),
                ),
                Intent::Bool { times } => Value::Bool(*times > 0),
                Intent::List { default, given } => {
                    let items = if given.is_empty() { default } else { given };
                    Value::List(items.iter().map(OsString::from).collect())
                }
            }
        }

        /// Values to write, one per occurrence (None for a bool).
        fn occurrences(&self) -> Vec<Option<String>> {
            match self {
                Intent::String { given, .. } | Intent::List { given, .. } => {
                    given.iter().cloned().map(Some).collect()
                }
                Intent::Bool { times } => vec![None; *times],
            }
        }
    }

    /// Flag values and positionals: never start with `-`, which reads as a flag.
    fn word() -> impl Generator<String> {
        gs::from_regex("([a-z ='\"$][a-z ='\"$-]{0,3})?").fullmatch(true)
    }

    fn word_list() -> impl Generator<Vec<String>> {
        gs::vecs(word()).max_size(2)
    }

    #[hegel::composite]
    fn intent(tc: &TestCase) -> Intent {
        match tc.draw(gs::sampled_from(&[0u8, 1, 2][..])) {
            0 => Intent::String {
                default: tc.draw(gs::optional(word())),
                given: tc.draw(word_list()),
            },
            1 => Intent::Bool {
                times: tc.draw(gs::integers::<usize>().max_value(2)),
            },
            _ => Intent::List {
                default: tc.draw(word_list()),
                given: tc.draw(word_list()),
            },
        }
    }

    /// Argv words for one occurrence. A short flag's attached value may not
    /// start with `=` (clap reads `-e=x` as `x`) or be empty (`-e` alone).
    fn render(flag: &Flag, value: Option<&str>, style: Style) -> Vec<String> {
        let attachable = value.is_some_and(|v| !v.is_empty() && !v.starts_with('='));
        let style = match (flag.short, style) {
            (None, _) => Style::Long,
            (Some(_), Style::ShortAttached) if !attachable && value.is_some() => Style::Short,
            _ => style,
        };
        let long = format!("--{}", flag.long);
        let short = format!("-{}", flag.short.unwrap_or(' '));

        match (value, style) {
            (None, Style::Long | Style::LongEq) => vec![long],
            (None, _) => vec![short],
            (Some(v), Style::Long) => vec![long, v.into()],
            (Some(v), Style::LongEq) => vec![format!("{long}={v}")],
            (Some(v), Style::Short) => vec![short, v.into()],
            (Some(v), Style::ShortAttached) => vec![format!("{short}{v}")],
        }
    }

    /// Flags in any style, interleaved with positionals and followed by
    /// `-- args`, parse to the model's values and positionals.
    #[hegel::test(test_cases = 300)]
    fn parses_like_model(tc: TestCase) {
        let count = tc.draw(gs::integers::<usize>().min_value(1).max_value(NAMES.len()));
        let mut intents = Vec::new();
        let mut flags = Vec::new();
        for i in 0..count {
            let intent = tc.draw(intent());
            let var = format!("__nargs_flag_{i}");
            flags.push(Flag {
                long: NAMES[i].into(),
                short: tc.draw(gs::booleans()).then_some(SHORTS[i]),
                kind: intent.kind(&var),
                var,
            });
            intents.push(intent);
        }
        let spec = spec(flags);

        let mut occurrences: Vec<Vec<String>> = Vec::new();
        for (flag, intent) in spec.flags.iter().zip(&intents) {
            for value in intent.occurrences() {
                let style = tc.draw(gs::sampled_from(&STYLES[..]));
                occurrences.push(render(flag, value.as_deref(), style));
            }
        }
        let positionals = tc.draw(word_list());

        // Interleave occurrences and positionals, keeping each one's order.
        let mut argv: Vec<String> = Vec::new();
        let (mut f, mut p) = (
            occurrences.into_iter().peekable(),
            positionals.iter().peekable(),
        );
        while f.peek().is_some() || p.peek().is_some() {
            let take_flag = p.peek().is_none() || (f.peek().is_some() && tc.draw(gs::booleans()));
            if take_flag {
                argv.extend(f.next().unwrap());
            } else {
                argv.push(p.next().unwrap().clone());
            }
        }

        let mut want_positionals: Vec<OsString> = positionals.iter().map(OsString::from).collect();
        let after_dashes =
            tc.draw(gs::vecs(gs::from_regex("-?[a-z-]{0,3}").fullmatch(true)).max_size(2));
        if !after_dashes.is_empty() {
            argv.push("--".into());
            argv.extend(after_dashes.iter().cloned());
            want_positionals.extend(after_dashes.iter().map(OsString::from));
        }

        let argv: Vec<OsString> = argv.into_iter().map(OsString::from).collect();
        let parsed = spec
            .parse(&argv)
            .unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        let want: Vec<Value> = intents.iter().map(Intent::expected).collect();
        assert_eq!(parsed.values, want, "{argv:?}");
        assert_eq!(parsed.positionals, want_positionals, "{argv:?}");
    }

    /// Runs bash `script` with `$1` = `arg`; returns stdout.
    fn bash(script: &str, arg: &[u8]) -> Vec<u8> {
        let out = Command::new("bash")
            .args(["-c", script, "_"])
            .arg(OsString::from_vec(arg.to_vec()))
            .output()
            .expect("bash");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    /// Any bytes but NUL, which argv can't hold.
    fn bytes() -> impl Generator<Vec<u8>> {
        gs::vecs(gs::integers::<u8>().min_value(1)).max_size(8)
    }

    /// `quote` gives one word that bash evaluates back to the bytes.
    #[hegel::test(test_cases = 64)]
    fn quote_round_trips(tc: TestCase) {
        let value = tc.draw(bytes());
        let script = "eval \"x=$1\"; printf %s \"$x\"";
        assert_eq!(bash(script, &quote(&value)), value);
    }

    /// A list's transport value rebuilds the list in bash, as the scripts do.
    #[hegel::test(test_cases = 64)]
    fn words_round_trip(tc: TestCase) {
        let items: Vec<OsString> = tc
            .draw(gs::vecs(bytes()).max_size(4))
            .into_iter()
            .map(OsString::from_vec)
            .collect();
        let script =
            "eval \"t=$1\"; eval \"a=($t)\"; for i in \"${a[@]}\"; do printf '%s\\0' \"$i\"; done";

        let mut want = Vec::new();
        for item in &items {
            want.extend_from_slice(item.as_bytes());
            want.push(0);
        }
        assert_eq!(bash(script, &quote(&words(&items))), want);
    }
}

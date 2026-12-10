//! A command's declared flags: parsing argv against them, and the shell code
//! that hands the values to the command's scripts.
//!
//! The spec comes from tree.nix, which also names the shell variables: this
//! module never derives a variable name.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

use clap::{Arg, ArgAction, value_parser};
use serde::Deserialize;

/// Positionals' arg id; flag names never start with `_`.
const POSITIONALS: &str = "__args";
/// Ask for help; reserved, as lib/flags.nix enforces.
const HELP_SHORT: &str = "-h";
const HELP_LONG: &str = "--help";
/// The command as typed (`dev db migrate`), for usage: the CLI sets it for
/// `__parse`, whose shell unsets it.
pub const COMMAND_VAR: &str = "__nargs_command";

#[derive(Debug, Clone, Deserialize)]
pub struct Spec {
    /// The command's name, for usage and errors.
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub flags: Vec<Flag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Flag {
    /// `--long`.
    pub long: String,
    #[serde(default)]
    pub description: String,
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
    /// `--flag value`, repeatable. A bash array can't be exported, so item
    /// `i` travels raw in `<transport>__<i>` and the count in `<transport>__n`.
    /// One variable per item: each stays within the kernel's per-string limit.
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

    /// Flags anywhere in `args` (GNU style); `--` ends them. A flag that takes
    /// a value takes the next word even if it starts with `-`, as getopt does.
    /// `-h`/`--help` is an error of kind `DisplayHelp`.
    pub fn parse(&self, args: &[OsString]) -> Result<Parsed, clap::Error> {
        let mut matches = self.command().try_get_matches_from(args)?;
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

    /// Whether `args` ask for help: `-h`/`--help` where it would read as a
    /// flag, so never after `--` or as a flag's value. Without flags, args are
    /// free-form: any such word before `--`.
    pub fn wants_help(&self, args: &[OsString]) -> bool {
        if self.flags.is_empty() {
            return args.iter().take_while(|a| *a != "--").any(|a| is_help(a));
        }
        self.parse(args)
            .is_err_and(|e| e.kind() == clap::error::ErrorKind::DisplayHelp)
    }

    /// The description, usage and flags.
    pub fn help(&self) -> String {
        let help = self.command().render_help().to_string();
        if self.description.is_empty() {
            return help;
        }
        // Not in the template, where `{` is markup.
        format!("{}\n\n{help}", self.description)
    }

    fn command(&self) -> clap::Command {
        let command = clap::Command::new(self.name.clone())
            // Positionals are free-form: the usage line says enough.
            .help_template("{usage-heading} {usage}\n\nOptions:\n{options}\n")
            .no_binary_name(true)
            .disable_version_flag(true)
            .args_override_self(true)
            .arg(
                Arg::new(POSITIONALS)
                    .value_name("ARGS")
                    .num_args(0..)
                    .action(ArgAction::Append)
                    .value_parser(value_parser!(OsString)),
            );
        self.flags.iter().fold(command, |c, f| c.arg(f.arg()))
    }

    /// Bash that exports each flag's value and sets `$@` to the positionals.
    pub fn shell(&self, parsed: &Parsed) -> Vec<u8> {
        let mut out = Vec::new();
        let mut export = |var: &str, word: &[u8]| {
            out.extend_from_slice(format!("export {var}=").as_bytes());
            out.extend_from_slice(word);
            out.push(b'\n');
        };

        for (flag, value) in self.flags.iter().zip(&parsed.values) {
            match (&flag.kind, value) {
                (Kind::List { transport, .. }, Value::List(items)) => {
                    export(
                        &format!("{transport}__n"),
                        items.len().to_string().as_bytes(),
                    );
                    for (i, item) in items.iter().enumerate() {
                        export(&format!("{transport}__{i}"), &quote(item.as_bytes()));
                    }
                }
                (_, Value::String(s)) => export(&flag.var, &quote(s.as_bytes())),
                (_, Value::Bool(b)) => export(&flag.var, b.to_string().as_bytes()),
                (_, Value::List(_)) => unreachable!("list value for a non-list flag"),
            }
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
        let mut arg = Arg::new(self.long.clone())
            .long(self.long.clone())
            .help(self.description.clone());
        if let Some(short) = self.short {
            arg = arg.short(short);
        }

        match &self.kind {
            Kind::Bool => arg.action(ArgAction::SetTrue),
            Kind::String { default } => {
                let arg = arg
                    .action(ArgAction::Set)
                    .allow_hyphen_values(true)
                    .value_parser(value_parser!(OsString));
                match default {
                    Some(d) => arg.default_value(d.clone()),
                    None => arg,
                }
            }
            Kind::List { default, .. } => arg
                .action(ArgAction::Append)
                .allow_hyphen_values(true)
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

/// `-h` or `--help`, which ask for help.
pub fn is_help(word: &OsStr) -> bool {
    word == HELP_SHORT || word == HELP_LONG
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
    use std::io::Write;
    use std::os::unix::ffi::OsStringExt;
    use std::process::{Command, Stdio};

    fn spec(flags: Vec<Flag>) -> Spec {
        Spec {
            name: "deploy".into(),
            description: String::new(),
            flags,
        }
    }

    fn flag(long: &str, short: Option<char>, kind: Kind) -> Flag {
        Flag {
            long: long.into(),
            description: if long == "env" {
                "target environment".into()
            } else {
                String::new()
            },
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

    /// `-h`/`--help` before `--` asks for help; after it, it's a positional.
    #[test]
    fn help_flag() {
        for args in [&["x", "-h"][..], &["--help", "--nope"]] {
            let err = deploy().parse(&os(args)).unwrap_err();
            assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp, "{args:?}");
        }
        let parsed = deploy().parse(&os(&["--", "-h"])).unwrap();
        assert_eq!(parsed.positionals, os(&["-h"]));
    }

    #[test]
    fn wants_help() {
        let spec = deploy();
        for (args, want) in [
            (&["x", "-h"][..], true),
            (&["--help"], true),
            (&["-nh"], true),
            (&["--", "-h"], false),
            (&["--env", "--help"], false),
            (&["x"], false),
            (&["--nope"], false),
            // Bad args: the script reports them, not help.
            (&["--nope", "-h"], false),
            (&["-e", "-h", "--nope"], false),
            (&["--nope", "--", "-h"], false),
        ] {
            assert_eq!(spec.wants_help(&os(args)), want, "{args:?}");
        }
    }

    #[test]
    fn help_shows_usage_and_flags() {
        let mut spec = deploy();
        spec.description = "deploy {usage} a service".into();
        let help = spec.help();
        for want in [
            "deploy {usage} a service",
            "Usage: deploy [OPTIONS] [ARGS]...",
            "-e, --env <env>",
            "target environment",
            "[default: staging]",
            "-n, --dry-run",
            "--tag <tag>",
        ] {
            assert!(help.contains(want), "{want:?} not in:\n{help}");
        }
    }

    /// No flags: anything else is free-form, so only the words themselves.
    #[test]
    fn wants_help_without_flags() {
        let spec = spec(vec![]);
        assert!(spec.wants_help(&os(&["-x", "a", "--help"])));
        assert!(!spec.wants_help(&os(&["-x", "--", "-h"])));
    }

    #[test]
    fn help_without_flags() {
        let help = spec(vec![]).help();
        assert!(help.starts_with("Usage: deploy [ARGS]..."), "{help}");
    }

    /// As getopt: a value may start with `-`.
    #[test]
    fn values_may_start_with_dash() {
        let parsed = deploy()
            .parse(&os(&["--env", "-5", "--tag", "--env", "-e", "-x"]))
            .unwrap();
        assert_eq!(parsed.values[0], Value::String("-x".into()));
        assert_eq!(parsed.values[2], Value::List(os(&["--env"])));
    }

    #[test]
    fn last_string_wins() {
        let parsed = deploy().parse(&os(&["--env", "a", "-e", "b"])).unwrap();
        assert_eq!(parsed.values[0], Value::String("b".into()));
    }

    #[test]
    fn rejects_unknown_and_missing_value() {
        for args in [&["--nope"][..], &["--env"]] {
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
             export __nargs_list_tag__n=1\n\
             export __nargs_list_tag__0='x'\n\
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

    /// Flag values may start with `-`: the flag takes the next word regardless.
    fn value() -> impl Generator<String> {
        gs::from_regex("[a-z ='\"$-]{0,4}").fullmatch(true)
    }

    /// Positionals: never start with `-`, which reads as a flag.
    fn word() -> impl Generator<String> {
        gs::from_regex("([a-z ='\"$][a-z ='\"$-]{0,3})?").fullmatch(true)
    }

    fn word_list() -> impl Generator<Vec<String>> {
        gs::vecs(word()).max_size(2)
    }

    fn value_list() -> impl Generator<Vec<String>> {
        gs::vecs(value()).max_size(2)
    }

    #[hegel::composite]
    fn intent(tc: &TestCase) -> Intent {
        match tc.draw(gs::sampled_from(&[0u8, 1, 2][..])) {
            0 => Intent::String {
                default: tc.draw(gs::optional(value())),
                given: tc.draw(value_list()),
            },
            1 => Intent::Bool {
                times: tc.draw(gs::integers::<usize>().max_value(2)),
            },
            _ => Intent::List {
                default: tc.draw(value_list()),
                given: tc.draw(value_list()),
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
                description: String::new(),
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

    /// lib/flags.nix's `rebuild` for a list flag `tag`.
    const REBUILD: &str = r#"__nargs_flag_tag=()
for ((__nargs_i = 0; __nargs_i < __nargs_list_tag__n; __nargs_i++)); do
  __nargs_v=__nargs_list_tag__$__nargs_i
  __nargs_flag_tag+=("${!__nargs_v}")
done
for i in "${__nargs_flag_tag[@]}"; do printf '%s\0' "$i"; done"#;

    /// Evals the shell for `items` as `--tag`, then rebuilds the list in a
    /// child process, as a command's inner script does; returns its items.
    fn through_scripts(items: &[OsString]) -> Vec<u8> {
        let spec = deploy();
        let parsed = Parsed {
            values: vec![
                Value::String("".into()),
                Value::Bool(false),
                Value::List(items.to_vec()),
            ],
            positionals: vec![],
        };
        // On stdin, as `$(nargs __parse ...)` delivers it: an argument this
        // big would hit the very limit under test.
        let child = String::from_utf8(quote(REBUILD.as_bytes())).unwrap();
        let mut bash = Command::new("bash")
            .args(["-c", &format!("eval \"$(cat)\"; exec bash -c {child}")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("bash");
        bash.stdin
            .take()
            .unwrap()
            .write_all(&spec.shell(&parsed))
            .unwrap();
        let out = bash.wait_with_output().unwrap();
        assert!(out.status.success(), "bash exited {}", out.status);
        out.stdout
    }

    fn nul_joined(items: &[OsString]) -> Vec<u8> {
        let mut out = Vec::new();
        for item in items {
            out.extend_from_slice(item.as_bytes());
            out.push(0);
        }
        out
    }

    /// A list survives export to a child process and the rebuild there.
    #[hegel::test(test_cases = 64)]
    fn list_round_trips(tc: TestCase) {
        let items: Vec<OsString> = tc
            .draw(gs::vecs(bytes()).max_size(4))
            .into_iter()
            .map(OsString::from_vec)
            .collect();
        assert_eq!(through_scripts(&items), nul_joined(&items));
    }

    /// Any item argv can hold fits: quoted in one variable, a 100 KB `'...'`
    /// item would be 400 KB, past the kernel's 128 KiB per string.
    #[test]
    fn large_list_item_fits() {
        let items = vec![OsString::from_vec(vec![b'\''; 100_000])];
        assert_eq!(through_scripts(&items), nul_joined(&items));
    }
}

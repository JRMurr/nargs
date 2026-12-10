//! `<name> [words...] [args...]`: runs the command the longest prefix of words
//! names with the remaining args, or lists the namespace it names.
//! `__complete words...` and `__completions <shell>` serve shell completion.
//! `__parse <spec> args...` parses a command's flags; its scripts call it.

mod completions;
mod config;
mod eval;
mod flags;
mod root;
mod tree;

use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use config::Config;
use eval::Evaluator;
use flags::Spec;
use tree::{Color, Node};

const EXIT_USAGE: u8 = 2;
/// nargs failed (setup, eval, build) before running the command, as with env(1).
/// A command that itself exits 125 is indistinguishable.
const EXIT_NARGS: u8 = 125;

const COMPLETE: &str = "__complete";
const COMPLETIONS: &str = "__completions";
const PARSE: &str = "__parse";

/// Why nargs stopped before running a command.
enum Failure {
    /// Printed as `<name>: <message>`.
    Message(String),
    /// Already reported, e.g. by the evaluator on its stderr.
    Reported,
}

impl From<String> for Failure {
    fn from(message: String) -> Failure {
        Failure::Message(message)
    }
}

impl From<eval::Error> for Failure {
    fn from(e: eval::Error) -> Failure {
        match e {
            eval::Error::Spawn(message) => Failure::Message(message),
            eval::Error::Failed => Failure::Reported,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Built commands call this without mkCli's settings.
    if args.first().is_some_and(|a| a == PARSE) {
        return parse_flags(&args[1..]);
    }

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => return fail("nargs", Failure::Message(message)),
    };

    match run(&config, &args) {
        Ok(code) => code,
        Err(failure) => fail(&config.name, failure),
    }
}

/// `__parse <spec.json> args...`: prints bash that exports the flags' values and
/// sets `$@` to the positionals. `-h`/`--help`: bash that prints help and exits 0.
/// Bad args: usage on stderr, exit 2.
fn parse_flags(args: &[OsString]) -> ExitCode {
    let Some((spec_path, rest)) = args.split_first() else {
        return fail("nargs", Failure::Message(format!("{PARSE}: no spec")));
    };
    let spec = std::fs::read(spec_path)
        .map_err(|e| e.to_string())
        .and_then(|json| flags::Spec::parse_json(&json).map_err(|e| e.to_string()));
    let mut spec = match spec {
        Ok(spec) => spec,
        Err(e) => {
            let message = format!("{PARSE}: {}: {e}", spec_path.to_string_lossy());
            return fail("nargs", Failure::Message(message));
        }
    };

    // The spec knows only the command's own name.
    if let Some(name) = std::env::var_os(flags::COMMAND_VAR) {
        spec.name = name.to_string_lossy().into_owned();
    }

    match spec.parse(rest) {
        Ok(parsed) => {
            let mut shell = format!("unset {}\n", flags::COMMAND_VAR).into_bytes();
            shell.extend_from_slice(&spec.shell(&parsed));
            let _ = std::io::stdout().write_all(&shell);
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == clap::error::ErrorKind::DisplayHelp => {
            let mut shell = b"printf '%s' ".to_vec();
            shell.extend_from_slice(&flags::quote(spec.help().as_bytes()));
            shell.extend_from_slice(b"\nexit 0\n");
            let _ = std::io::stdout().write_all(&shell);
            ExitCode::SUCCESS
        }
        Err(e) => {
            err(&e.render().to_string());
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn fail(name: &str, failure: Failure) -> ExitCode {
    if let Failure::Message(message) = failure {
        eprintln!("{name}: {message}");
    }
    ExitCode::from(EXIT_NARGS)
}

fn run(config: &Config, args: &[OsString]) -> Result<ExitCode, Failure> {
    if args.first().is_some_and(|a| a == COMPLETIONS) {
        let shell = args.get(1).map(|s| s.to_string_lossy()).unwrap_or_default();
        let script = completions::script(&shell, &config.name).ok_or_else(|| {
            format!(
                "completions: unknown shell '{shell}' ({})",
                completions::SHELLS
            )
        })?;
        out(&script);
        return Ok(ExitCode::SUCCESS);
    }

    let root = root::find(&config.file)?;
    let kind = eval::Kind::parse(&config.evaluator)
        .ok_or_else(|| format!("unknown evaluator: {}", config.evaluator))?;
    let cli = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
    let evaluator = Evaluator::new(kind, config, &root, &cli);
    let meta = evaluator.meta()?;
    let tree = Node::parse(&meta).map_err(|e| format!("bad meta from evaluator: {e}"))?;

    if args.first().is_some_and(|a| a == COMPLETE) {
        out(&tree.complete(&args[1..]));
        return Ok(ExitCode::SUCCESS);
    }

    let walk = tree.walk(args);
    let node = walk.target();
    let path = walk.path();

    if !node.runnable {
        if walk.rest.first().is_some_and(|w| flags::is_help(w)) {
            out(&namespace_help(node, &path));
            return Ok(ExitCode::SUCCESS);
        }
        return Ok(namespace(config, node, &path, walk.rest.first()));
    }

    if let Some(error) = &node.error {
        return Err(error.clone().into());
    }

    let spec = command_spec(config, node, &path);
    if spec.wants_help(walk.rest) {
        out(&command_help(&spec, node, &path));
        return Ok(ExitCode::SUCCESS);
    }

    let out = evaluator.build(&path)?;
    let mut command = Command::new(&out);
    command.args(walk.rest);
    if !node.flags.is_empty() {
        command.env(flags::COMMAND_VAR, &spec.name);
    }
    for key in config::BAKED {
        command.env_remove(key);
    }
    let error = command.exec();
    Err(format!("{}: {error}", out.display()).into())
}

/// A command's help, from meta: no build.
fn command_spec(config: &Config, node: &Node, path: &[String]) -> Spec {
    let mut words = vec![config.name.clone()];
    words.extend(path.iter().cloned());
    Spec {
        name: words.join(" "),
        description: node.description.clone(),
        flags: node.flags.clone(),
    }
}

/// Usage and flags, then any subcommands.
fn command_help(spec: &Spec, node: &Node, path: &[String]) -> String {
    let help = spec.help();
    let listing = node.listing(path, color(&std::io::stdout()));
    if listing.is_empty() {
        return help;
    }
    format!("{help}\nCommands:\n{listing}")
}

/// The description, then the listing.
fn namespace_help(node: &Node, path: &[String]) -> String {
    let listing = node.listing(path, color(&std::io::stdout()));
    if node.description.is_empty() {
        return listing;
    }
    format!("{}\n\n{listing}", node.description)
}

/// Color for a terminal, unless `NO_COLOR` is set (no-color.org).
fn color(stream: &impl IsTerminal) -> Color {
    let disabled = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if disabled || !stream.is_terminal() {
        return Color::Never;
    }
    Color::Always
}

/// A namespace reached: list its commands, or reject the word that named no child.
fn namespace(config: &Config, node: &Node, path: &[String], word: Option<&OsString>) -> ExitCode {
    let errors: String = node.errors().iter().map(|e| format!("{e}\n")).collect();

    let Some(word) = word else {
        err(&errors);
        out(&node.listing(path, color(&std::io::stdout())));
        return ExitCode::SUCCESS;
    };
    let listing = node.listing(path, color(&std::io::stderr()));

    let mut words = path.to_vec();
    words.push(word.to_string_lossy().into_owned());
    err(&format!(
        "{}: unknown command: {}\n{errors}{listing}",
        config.name,
        words.join(" ")
    ));
    ExitCode::from(EXIT_USAGE)
}

// A closed pipe (e.g. `dev | head`) is not an error worth reporting.
fn out(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn err(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

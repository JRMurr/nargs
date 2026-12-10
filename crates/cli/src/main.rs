//! `<name> [words...] [args...]`: runs the command the longest prefix of words
//! names with the remaining args, or lists the namespace it names.
//! `__complete words...` and `__completions <shell>` serve shell completion.

mod completions;
mod config;
mod eval;
mod root;
mod tree;

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use config::Config;
use eval::Evaluator;
use tree::Node;

const EXIT_USAGE: u8 = 2;
/// nargs failed (setup, eval, build) before running the command, as with env(1).
/// A command that itself exits 125 is indistinguishable.
const EXIT_NARGS: u8 = 125;

const COMPLETE: &str = "__complete";
const COMPLETIONS: &str = "__completions";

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
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => return fail("nargs", Failure::Message(message)),
    };

    match run(&config, &args) {
        Ok(code) => code,
        Err(failure) => fail(&config.name, failure),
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
    let evaluator = Evaluator::new(kind, config, &root);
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
        return Ok(namespace(config, node, &path, walk.rest.first()));
    }

    if let Some(error) = &node.error {
        return Err(error.clone().into());
    }

    let out = evaluator.build(&path)?;
    let mut command = Command::new(&out);
    command.args(walk.rest);
    for key in config::BAKED {
        command.env_remove(key);
    }
    let error = command.exec();
    Err(format!("{}: {error}", out.display()).into())
}

/// A namespace reached: list its commands, or reject the word that named no child.
fn namespace(config: &Config, node: &Node, path: &[String], word: Option<&OsString>) -> ExitCode {
    let errors: String = node.errors().iter().map(|e| format!("{e}\n")).collect();
    let listing = node.listing(path);

    let Some(word) = word else {
        err(&errors);
        out(&listing);
        return ExitCode::SUCCESS;
    };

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

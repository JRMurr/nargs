//! Settings mkCli bakes into `bin/<name>`, passed in the environment.

use std::ffi::OsString;
use std::path::PathBuf;

/// Variables mkCli sets. Removed before running a command, so they don't leak into it.
pub const BAKED: &[&str] = &[NAME, LIB, FILE, INPUTS, NIXPKGS, DEFAULT_EVALUATOR, IETS];

const NAME: &str = "NARGS_NAME";
const LIB: &str = "NARGS_LIB";
const FILE: &str = "NARGS_FILE";
const INPUTS: &str = "NARGS_INPUTS";
const NIXPKGS: &str = "NARGS_NIXPKGS";
const DEFAULT_EVALUATOR: &str = "NARGS_DEFAULT_EVALUATOR";
const IETS: &str = "NARGS_IETS";
/// Set by the user to override the default evaluator.
const EVALUATOR: &str = "NARGS_EVALUATOR";

pub struct Config {
    /// The CLI's name, as typed.
    pub name: String,
    /// nargs's Nix library (entry.nix).
    pub lib: PathBuf,
    /// Commands file, relative to the project root.
    pub file: String,
    pub inputs: String,
    pub nixpkgs: OsString,
    /// "nix" | "iets"; validated when first needed.
    pub evaluator: String,
    pub iets: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let evaluator = non_empty(EVALUATOR).map_or_else(|| string(DEFAULT_EVALUATOR), Ok)?;
        Ok(Config {
            name: string(NAME)?,
            lib: var(LIB)?.into(),
            file: string(FILE)?,
            inputs: string(INPUTS)?,
            nixpkgs: var(NIXPKGS)?,
            evaluator,
            iets: std::env::var_os(IETS)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        })
    }
}

fn var(key: &str) -> Result<OsString, String> {
    std::env::var_os(key).ok_or_else(|| format!("{key} not set; run nargs through mkCli"))
}

fn string(key: &str) -> Result<String, String> {
    var(key)?
        .into_string()
        .map_err(|_| format!("{key} is not UTF-8"))
}

fn non_empty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

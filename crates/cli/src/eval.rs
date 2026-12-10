//! Driver for the Nix evaluators: evaluates entry.nix and builds commands.
//! Their stderr passes through; a failure has already been reported there.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Config;

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Nix,
    Iets,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        match name {
            "nix" => Some(Kind::Nix),
            "iets" => Some(Kind::Iets),
            _ => None,
        }
    }
}

pub enum Error {
    /// The evaluator could not be started.
    Spawn(String),
    /// It ran and failed; its stderr said why.
    Failed,
}

pub struct Evaluator {
    kind: Kind,
    /// iets to run; from PATH if unset.
    iets: Option<PathBuf>,
    /// entry.nix and its `--argstr`s.
    entry: Vec<OsString>,
}

impl Evaluator {
    /// `cli`: this binary, which commands with flags call to parse them.
    pub fn new(kind: Kind, config: &Config, root: &Path, cli: &Path) -> Evaluator {
        let mut entry: Vec<OsString> = vec![config.lib.join("entry.nix").into()];
        let args = [
            ("root", root.as_os_str()),
            ("file", config.file.as_ref()),
            ("inputs", config.inputs.as_ref()),
            ("nixpkgs", config.nixpkgs.as_ref()),
            ("cli", cli.as_os_str()),
        ];
        for (name, value) in args {
            entry.extend(["--argstr".into(), name.into(), value.into()]);
        }

        Evaluator {
            kind,
            iets: config.iets.clone(),
            entry,
        }
    }

    /// entry.nix's `meta` as JSON.
    pub fn meta(&self) -> Result<Vec<u8>, Error> {
        let mut cmd = match self.kind {
            Kind::Nix => command("nix-instantiate", &["--eval", "--strict", "--json"]),
            Kind::Iets => command(self.iets_bin(), &["eval", "--impure", "--json"]),
        };
        cmd.args(&self.entry).args(["-A", "meta"]);
        stdout(cmd)
    }

    /// Builds the command at `path` (keys from the root) and returns its out path.
    /// Keys go in as data, not an -A path, so none needs quoting or can be a functor.
    pub fn build(&self, path: &[String]) -> Result<PathBuf, Error> {
        let mut cmd = match self.kind {
            Kind::Nix => command("nix-build", &["--quiet", "--no-out-link"]),
            // Without -o, iets links nothing: the same as --no-out-link.
            Kind::Iets => command(self.iets_bin(), &["build", "--impure"]),
        };
        let path = serde_json::to_string(path).expect("strings serialize");
        cmd.args(&self.entry)
            .args(["--argstr", "path", &path, "-A", "drv"]);

        let out = stdout(cmd)?;
        let out = String::from_utf8_lossy(&out);
        Ok(PathBuf::from(out.trim_end_matches('\n')))
    }

    fn iets_bin(&self) -> &str {
        self.iets
            .as_deref()
            .and_then(Path::to_str)
            .unwrap_or("iets")
    }
}

fn command(program: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

fn stdout(mut cmd: Command) -> Result<Vec<u8>, Error> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| Error::Spawn(format!("{program}: {e}")))?;
    if !out.status.success() {
        return Err(Error::Failed);
    }
    Ok(out.stdout)
}

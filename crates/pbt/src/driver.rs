//! Builds `dev` once and runs it against a tree written to a temp project.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::render;
use crate::tree::Node;

pub const NAME: &str = "dev";
const FILE: &str = "commands.nix";

#[derive(Debug, Clone, Copy)]
pub enum Evaluator {
    Nix,
    Iets,
}

impl Evaluator {
    fn as_str(self) -> &'static str {
        match self {
            Evaluator::Nix => "nix",
            Evaluator::Iets => "iets",
        }
    }
}

fn stdout(cmd: &mut Command) -> String {
    let out = cmd.output().expect("spawn");
    assert!(
        out.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// `dev` from this checkout; `NARGS_DEV` overrides.
fn dev() -> &'static Path {
    static DEV: OnceLock<PathBuf> = OnceLock::new();
    DEV.get_or_init(|| {
        if let Ok(dev) = std::env::var("NARGS_DEV") {
            return dev.into();
        }

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let expr = format!(
            "(builtins.getFlake \"{}\").lib.mkCli (import <nixpkgs> {{ }}) {{ name = \"{NAME}\"; file = \"{FILE}\"; inputs = \"none\"; }}",
            repo.display()
        );
        let out = stdout(Command::new("nix").args(["build", "--no-link", "--print-out-paths", "--impure", "--expr", &expr]));
        PathBuf::from(out).join("bin").join(NAME)
    })
}

/// PATH with a real nix first: on some machines `nix` is a wrapper.
fn nix_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let nix =
            stdout(Command::new("nix-build").args(["--no-out-link", "<nixpkgs>", "-A", "nix"]));
        format!("{nix}/bin:{}", std::env::var("PATH").unwrap())
    })
}

/// A project dir holding the tree's commands file; removed on drop.
pub struct Project {
    dir: PathBuf,
}

impl Project {
    pub fn new(root: &Node) -> Self {
        Project::from_nix(&render::commands_nix(root))
    }

    /// A project whose commands file is `commands_nix`.
    pub fn from_nix(commands_nix: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Not under CARGO_MANIFEST_DIR: a nix-built binary's is its build dir.
        let dir = std::env::temp_dir()
            .join("nargs-pbt")
            .join(format!("project-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), commands_nix).unwrap();
        Project { dir }
    }

    pub fn run(&self, evaluator: Evaluator, argv: &[String]) -> Output {
        let mut cmd = Command::new(dev());
        cmd.args(argv)
            .current_dir(&self.dir)
            .env("NARGS_ROOT", &self.dir)
            .env("NARGS_EVALUATOR", evaluator.as_str());
        if let Evaluator::Nix = evaluator {
            cmd.env("PATH", nix_path());
        }
        cmd.output().expect("spawn dev")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        // Kept on failure for inspection.
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

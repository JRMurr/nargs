//! Finding the project root: the directory holding the commands file.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `NARGS_ROOT` if set; else the git toplevel if it holds `file`; else the
/// nearest ancestor of the working directory that holds it.
pub fn find(file: &str) -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os("NARGS_ROOT").filter(|r| !r.is_empty()) {
        return fs::canonicalize(&root)
            .map_err(|e| format!("NARGS_ROOT {}: {e}", root.to_string_lossy()));
    }

    if let Some(toplevel) = git_toplevel().filter(|t| t.join(file).exists()) {
        return Ok(toplevel);
    }

    let cwd = cwd().map_err(|e| format!("working directory: {e}"))?;
    nearest(&cwd, file).ok_or_else(|| format!("no {file} found"))
}

fn git_toplevel() -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let text = String::from_utf8(out.stdout).ok()?;
    Some(PathBuf::from(text.trim_end_matches('\n')))
}

/// The working directory as the shell names it: `$PWD` keeps symlinks, so a
/// project reached through one is found from its symlinked parents. Like bash,
/// `$PWD` is trusted only if it is absolute and is the working directory.
fn cwd() -> std::io::Result<PathBuf> {
    let real = std::env::current_dir()?;
    let Some(pwd) = std::env::var_os("PWD").map(PathBuf::from) else {
        return Ok(real);
    };
    if !pwd.is_absolute() {
        return Ok(real);
    }

    let (Ok(a), Ok(b)) = (fs::metadata(&pwd), fs::metadata(".")) else {
        return Ok(real);
    };
    if a.dev() == b.dev() && a.ino() == b.ino() {
        Ok(pwd)
    } else {
        Ok(real)
    }
}

/// The nearest of `dir` and its ancestors holding `file`.
fn nearest(dir: &Path, file: &str) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(file).exists())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_walks_up() {
        let tmp = std::env::temp_dir().join(format!("nargs-root-{}", std::process::id()));
        let sub = tmp.join("a/b");
        fs::create_dir_all(&sub).unwrap();
        fs::write(tmp.join("a/commands.nix"), "").unwrap();

        assert_eq!(nearest(&sub, "commands.nix"), Some(tmp.join("a")));
        assert_eq!(nearest(&sub, "missing.nix"), None);

        fs::remove_dir_all(&tmp).unwrap();
    }
}

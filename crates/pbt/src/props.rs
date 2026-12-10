//! Properties of `dev` against a model, on random command trees and argv.
//!
//! Each case evaluates (and for a command, builds) with nix: ~0.3 s.

use hegel::TestCase;

use crate::driver::{Evaluator, NAME, Project};
use crate::model::{self, EXIT_NARGS, EXIT_USAGE, Outcome};
use crate::render;
use crate::tree;

/// First words the CLI handles itself; a top-level command so named is unreachable.
const CLI_WORDS: &[&str] = &["__complete", "__completions"];

/// `dev argv...` runs, lists or rejects as the model says.
pub fn resolves(tc: TestCase, evaluator: Evaluator) {
    let root = tc.draw(tree::tree());
    let argv = tc.draw(tree::argv(root.clone()));
    tc.assume(
        argv.first()
            .is_none_or(|w| !CLI_WORDS.contains(&w.as_str())),
    );
    let project = Project::new(&root);
    tc.note(&render::commands_nix(&root));

    let out = project.run(evaluator, &argv);
    let stdout = out.stdout;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let code = out.status.code();

    match model::resolve(NAME, &root, &argv) {
        Outcome::Ran(want) => {
            assert_eq!(code, Some(0), "stderr: {stderr}");
            assert_eq!(
                String::from_utf8_lossy(&stdout),
                String::from_utf8_lossy(&want)
            );
        }
        Outcome::Broken => assert_eq!(code, Some(EXIT_NARGS), "stderr: {stderr}"),
        Outcome::Listed(want) => {
            assert_eq!(code, Some(0), "stderr: {stderr}");
            assert_eq!(String::from_utf8_lossy(&stdout), want);
        }
        Outcome::Unknown(want) => {
            assert_eq!(code, Some(EXIT_USAGE), "stderr: {stderr}");
            assert!(stdout.is_empty());
            assert_eq!(stderr, want);
        }
    }
}

/// `dev __complete words...` prints the model's candidates.
pub fn completes(tc: TestCase, evaluator: Evaluator) {
    let root = tc.draw(tree::tree());
    let words = tc.draw(tree::argv(root.clone()));
    let project = Project::new(&root);
    tc.note(&render::commands_nix(&root));

    let mut argv = vec!["__complete".to_string()];
    argv.extend(words.iter().cloned());
    let out = project.run(evaluator, &argv);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        model::complete(&root, &words)
    );
}

/// `dev ns cmd argv...` with random flags: every script layer sees the
/// model's values, and the command the model's positionals.
pub fn parses(tc: TestCase, evaluator: Evaluator) {
    let case = tc.draw(crate::flags::case());
    let commands_nix = case.commands_nix();
    tc.note(&commands_nix);
    let project = Project::from_nix(&commands_nix);

    let out = project.run(evaluator, &case.argv());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stderr: {stderr}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&case.expected())
    );
}

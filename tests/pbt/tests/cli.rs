//! `dev` against a model, on random command trees and argv.
//!
//! Each case evaluates (and for a command, builds) with nix: ~0.3 s.
//! Scale with HEGEL_TEST_CASES for deeper runs.

use hegel::TestCase;
use nargs_pbt::driver::{Evaluator, NAME, Project};
use nargs_pbt::model::{self, EXIT_NARGS, EXIT_USAGE, Outcome};
use nargs_pbt::render;
use nargs_pbt::tree;

/// First words the CLI handles itself; a top-level command so named is unreachable.
const CLI_WORDS: &[&str] = &["__complete", "__completions"];

fn resolves(tc: TestCase, evaluator: Evaluator) {
    let root = tc.draw(tree::tree());
    let argv = tc.draw(tree::argv(root.clone()));
    tc.assume(argv.first().is_none_or(|w| !CLI_WORDS.contains(&w.as_str())));
    let project = Project::new(&root);
    tc.note(&render::commands_nix(&root));

    let out = project.run(evaluator, &argv);
    let stdout = out.stdout;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let code = out.status.code();

    match model::resolve(NAME, &root, &argv) {
        Outcome::Ran(want) => {
            assert_eq!(code, Some(0), "stderr: {stderr}");
            assert_eq!(String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&want));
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

fn completes(tc: TestCase, evaluator: Evaluator) {
    let root = tc.draw(tree::tree());
    let words = tc.draw(tree::argv(root.clone()));
    let project = Project::new(&root);
    tc.note(&render::commands_nix(&root));

    let mut argv = vec!["__complete".to_string()];
    argv.extend(words.iter().cloned());
    let out = project.run(evaluator, &argv);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), model::complete(&root, &words));
}

#[hegel::test(test_cases = 200)]
fn resolves_iets(tc: TestCase) {
    resolves(tc, Evaluator::Iets);
}

#[hegel::test(test_cases = 200)]
fn resolves_nix(tc: TestCase) {
    resolves(tc, Evaluator::Nix);
}

#[hegel::test(test_cases = 200)]
fn completes_iets(tc: TestCase) {
    completes(tc, Evaluator::Iets);
}

#[hegel::test(test_cases = 200)]
fn completes_nix(tc: TestCase) {
    completes(tc, Evaluator::Nix);
}

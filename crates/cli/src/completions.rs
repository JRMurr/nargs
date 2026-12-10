//! Shell completion scripts. Each runs `<name> __complete words...` from PATH at
//! every TAB, so one installed copy serves every project and follows edits.

const BASH: &str = include_str!("completions/bash");
const ZSH: &str = include_str!("completions/zsh");
const FISH: &str = include_str!("completions/fish");

pub const SHELLS: &str = "bash, zsh, fish";

/// The completion script for `shell`, or None if it is not supported.
pub fn script(shell: &str, name: &str) -> Option<String> {
    let template = match shell {
        "bash" => BASH,
        "zsh" => ZSH,
        "fish" => FISH,
        _ => return None,
    };
    Some(
        template
            .replace("@fn@", &function(name))
            .replace("@name@", name),
    )
}

/// A shell function name for the CLI: `_nargs_` and the name, other chars as `_`.
fn function(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("_nargs_{safe}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_name_is_safe() {
        assert_eq!(function("my-dev.cli"), "_nargs_my_dev_cli");
    }

    #[test]
    fn unknown_shell() {
        assert_eq!(script("tcsh", "dev"), None);
    }

    #[test]
    fn fills_template() {
        let bash = script("bash", "dev").unwrap();
        assert!(bash.contains("complete -o default -F _nargs_dev 'dev'"));
        assert!(!bash.contains("@fn@") && !bash.contains("@name@"));
    }
}

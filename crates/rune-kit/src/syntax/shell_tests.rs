//! Command lines in shell fences (`shell`).

use super::shell::{Dialect, command_line, dialect};
use super::{Paint, Syntax};

/// `code`'s coloured pieces with their kinds.
fn pieces<'a>(code: &'a str, lang: &str) -> Vec<(&'a str, Syntax)> {
    let d: Dialect = dialect(lang).unwrap_or_else(|| panic!("{lang} is a shell"));
    command_line(code, d)
        .into_iter()
        .map(|(r, p)| match p {
            Paint::Kind(k) => (&code[r], k),
            Paint::Color(_) => panic!("kinds only"),
        })
        .collect()
}

#[test]
fn colours_the_command_flags_and_strings_and_keeps_paths_whole() {
    use Syntax::*;
    let ps = pieces("node scripts/cargo-queue.mjs build -p ai-desktop", "powershell");
    assert_eq!(ps, [("node", Function), ("-p", Type)]);
    let sh = pieces("git commit -m \"fix: a\" -- src/a.rs && cargo test --features=x # done", "bash");
    assert_eq!(sh, [("git", Function), ("-m", Type), ("\"fix: a\"", String), ("--", Type), ("cargo", Function), ("--features", Type), ("# done", Comment)]);
}

#[test]
fn knows_assignments_keywords_variables_and_redirects() {
    use Syntax::*;
    let sh = pieces("FOO=1 make all > out.log\nfor f in *.rs; do rustfmt \"$f\"; done\necho ${HOME}/x", "sh");
    assert_eq!(
        sh,
        [("make", Function), ("for", Keyword), ("do", Keyword), ("rustfmt", Function), ("\"$f\"", String), ("done", Keyword), ("echo", Function)]
    );
    let ps = pieces("if ($x -eq 1) { Get-PSDrive D } <# note #>", "pwsh");
    assert_eq!(ps, [("if", Keyword), ("-eq", Type), ("Get-PSDrive", Function), ("<# note #>", Comment)]);
}

#[test]
fn a_session_colours_only_prompted_lines() {
    use Syntax::*;
    let s = pieces("$ ls -la\ntotal 8\n$ cat a.txt", "console");
    assert_eq!(s, [("ls", Function), ("-la", Type), ("cat", Function)]);
    assert_eq!(pieces("ls -la", "console"), [("ls", Function), ("-la", Type)], "no prompt anywhere: every line is a command");
    assert!(dialect("rust").is_none());
}

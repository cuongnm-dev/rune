//! Command lines in a shell fence (`bash`, `sh`, `zsh`, `fish`, `console`, PowerShell): the
//! command, its flags, strings, comments and reserved words take colour; every other argument,
//! a path included, stays one run in the text's colour.
//!
//! Method: the token classes interactive shells colour as you type, fish's `fish_color_command`,
//! `fish_color_option`, `fish_color_quote`, `fish_color_comment` and `fish_color_param` (one
//! colour for every plain argument), and PSReadLine's `Command`, `Parameter`, `String`,
//! `Comment` and `Default` colours. A console session (`console`, `terminal`, `shellsession`)
//! colours only the lines after a prompt, as GitHub's `shell-session` grammar does; its output
//! stays plain. Rejected: a general-purpose lexer's tokens (Highlights' PowerShell one split
//! `scripts/cargo-queue.mjs` into four colours, and a path is one argument to the reader).

use std::ops::Range;

use super::{Highlight, Syntax};

/// The shell a fence's language names, if any.
pub(crate) fn dialect(lang: &str) -> Option<Dialect> {
    const POSIX: [&str; 9] = ["bash", "sh", "shell", "zsh", "fish", "shellscript", "console", "terminal", "shellsession"];
    const PS: [&str; 4] = ["powershell", "pwsh", "ps1", "ps"];
    let is = |list: &[&str]| list.iter().any(|l| lang.eq_ignore_ascii_case(l));
    let session = ["console", "terminal", "shellsession"].iter().any(|l| lang.eq_ignore_ascii_case(l));
    if is(&POSIX) {
        Some(Dialect { ps: false, session })
    } else if is(&PS) {
        Some(Dialect { ps: true, session: false })
    } else {
        None
    }
}

/// A shell's lexical rules: PowerShell's (backtick escapes, `<# #>` comments) or POSIX ones, and
/// whether the fence is a session of prompts and output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dialect {
    pub(crate) ps: bool,
    pub(crate) session: bool,
}

const POSIX_WORDS: [&str; 16] = ["if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "function", "select", "time"];
const PS_WORDS: [&str; 22] = [
    "if", "elseif", "else", "foreach", "for", "while", "do", "until", "switch", "function", "filter", "param", "return", "try", "catch", "finally", "throw", "trap", "break", "continue", "begin", "process",
];
/// Reserved words after which the next word names something other than a command.
const NAMING: [&str; 6] = ["for", "case", "select", "function", "foreach", "filter"];

/// The highlights of `code`, a fence in `d`'s shell.
pub(crate) fn command_line(code: &str, d: Dialect) -> Vec<Highlight> {
    let b = code.as_bytes();
    let mut out: Vec<Highlight> = Vec::new();
    let mut push = |r: Range<usize>, k: Syntax| {
        if r.start < r.end {
            out.push((r, k.into()));
        }
    };
    let escape = if d.ps { b'`' } else { b'\\' };
    // A session colours only prompted lines, unless no line has a prompt.
    let prompted = d.session && code.lines().any(|l| prompt(l).is_some());
    let (mut i, mut at_cmd, mut redirect, mut line_start) = (0, true, false, true);
    while i < b.len() {
        if line_start {
            line_start = false;
            if prompted {
                let end = code[i..].find('\n').map_or(b.len(), |n| i + n);
                match prompt(&code[i..end]) {
                    Some(p) => i += p,
                    None => {
                        i = end;
                        continue;
                    }
                }
            }
        }
        let c = b[i];
        match c {
            b'\n' => {
                (at_cmd, redirect, line_start) = (true, false, true);
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            // A line continuation keeps the command going on the next line.
            _ if c == escape && b.get(i + 1) == Some(&b'\n') => i += 2,
            b'#' => {
                let end = code[i..].find('\n').map_or(b.len(), |n| i + n);
                push(i..end, Syntax::Comment);
                i = end;
            }
            b'<' if d.ps && b.get(i + 1) == Some(&b'#') => {
                let end = code[i..].find("#>").map_or(b.len(), |n| i + n + 2);
                push(i..end, Syntax::Comment);
                i = end;
            }
            b'|' | b';' | b'&' | b'(' | b'{' => {
                (at_cmd, redirect) = (true, false);
                i += 1;
            }
            b')' | b'}' => {
                at_cmd = false;
                i += 1;
            }
            b'>' | b'<' => {
                while i < b.len() && matches!(b[i], b'>' | b'<' | b'&') {
                    i += 1;
                }
                redirect = true;
            }
            _ => {
                let start = i;
                let mut strings: Vec<Range<usize>> = Vec::new();
                while i < b.len() && !matches!(b[i], b' ' | b'\t' | b'\r' | b'\n' | b'|' | b';' | b'&' | b'(' | b')' | b'{' | b'}' | b'<' | b'>') {
                    if matches!(b[i], b'"' | b'\'') {
                        let end = quoted(b, i, escape, d.ps);
                        strings.push(i..end);
                        i = end;
                    } else if b[i] == b'$' && b.get(i + 1) == Some(&b'{') {
                        // `${NAME}` is one variable, not a block holding a command.
                        i = code[i..].find('}').map_or(b.len(), |n| i + n + 1);
                    } else if b[i] == escape && i + 1 < b.len() {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                let word = &code[start..i];
                let words: &[&str] = if d.ps { &PS_WORDS } else { &POSIX_WORDS };
                let quote_led = strings.first().is_some_and(|s| s.start == start);
                if redirect {
                    redirect = false;
                } else if at_cmd && !quote_led && words.contains(&word) {
                    push(start..i, Syntax::Keyword);
                    at_cmd = !NAMING.contains(&word);
                    continue;
                } else if at_cmd && !quote_led && !word.starts_with(['$', '-']) && !word.as_bytes()[0].is_ascii_digit() && !assignment(word, d.ps) {
                    push(start..i, Syntax::Function);
                    at_cmd = false;
                    continue;
                } else if word.len() > 1 && word.starts_with('-') && !word.as_bytes()[1].is_ascii_digit() && !quote_led {
                    // `--name=value`: the flag is the part before the `=`.
                    let end = word.find('=').map_or(i, |n| start + n);
                    push(start..end, Syntax::Type);
                    strings.retain(|s| s.start >= end);
                }
                if !assignment(word, d.ps) {
                    at_cmd = false;
                }
                for s in strings {
                    push(s, Syntax::String);
                }
            }
        }
    }
    out
}

/// A session line's prompt (`$ `, `% `, `> `, `# ` or PowerShell's `PS C:\path> `): its length.
fn prompt(line: &str) -> Option<usize> {
    if let Some(rest) = line.strip_prefix("PS ") {
        return rest.find("> ").map(|n| 3 + n + 2);
    }
    ["$ ", "% ", "> ", "# "].iter().any(|p| line.starts_with(p)).then_some(2)
}

/// The end of the string starting at `b[i]` (a `'` or `"`), past its closing quote or at the
/// end of the code. A single-quoted string has no escapes, except PowerShell's doubled `''`.
fn quoted(b: &[u8], i: usize, escape: u8, ps: bool) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == q {
            if ps && b.get(j + 1) == Some(&q) {
                j += 2;
                continue;
            }
            return j + 1;
        }
        j += if q == b'"' && b[j] == escape { 2 } else { 1 };
    }
    b.len()
}

/// Whether `word` sets a variable for the command after it (POSIX `NAME=value`).
fn assignment(word: &str, ps: bool) -> bool {
    !ps && word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && !name.as_bytes()[0].is_ascii_digit())
}

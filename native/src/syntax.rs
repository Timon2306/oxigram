//! Lightweight, zero-dependency syntax highlighter for fenced code blocks.
//!
//! Covers common languages with a tiny single-pass tokenizer so Oxigram keeps
//! binary size and RAM usage near zero (no `syntect` grammars or caches).

use slint::{Color, ModelRc, VecModel};

use crate::{CodeLine, CodeToken};

const MAX_LINES: usize = 80;
const MAX_LINE_CHARS: usize = 76;
const MAX_BYTES: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    Rust,
    Python,
    Js,
    C,
    Shell,
    Sql,
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Keyword,
    String,
    Comment,
    Number,
    Type,
}

fn detect(lang: &str) -> Option<Lang> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "rs" | "rust" => Some(Lang::Rust),
        "py" | "python" => Some(Lang::Python),
        "js" | "jsx" | "ts" | "tsx" | "javascript" | "typescript" => Some(Lang::Js),
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "go" | "java" | "cs" | "kotlin" | "swift" => {
            Some(Lang::C)
        }
        "sh" | "bash" | "zsh" | "shell" | "ps1" | "powershell" => Some(Lang::Shell),
        "sql" => Some(Lang::Sql),
        "json" | "toml" | "yaml" | "yml" => Some(Lang::Data),
        _ => None,
    }
}

fn is_keyword(lang: Lang, word: &str) -> bool {
    match lang {
        Lang::Rust => matches!(
            word,
            "fn" | "let" | "mut" | "const" | "static" | "pub" | "use" | "mod" | "struct" | "enum"
                | "impl" | "trait" | "for" | "in" | "while" | "loop" | "if" | "else" | "match"
                | "return" | "break" | "continue" | "async" | "await" | "move" | "ref" | "where"
                | "type" | "as" | "crate" | "super" | "self" | "Self" | "true" | "false"
        ),
        Lang::Python => matches!(
            word,
            "def" | "class" | "import" | "from" | "as" | "return" | "yield" | "if" | "elif"
                | "else" | "for" | "while" | "in" | "not" | "and" | "or" | "is" | "try" | "except"
                | "finally" | "with" | "raise" | "pass" | "break" | "continue" | "lambda"
                | "async" | "await" | "True" | "False" | "None"
        ),
        Lang::Js => matches!(
            word,
            "function" | "const" | "let" | "var" | "return" | "if" | "else" | "for" | "while"
                | "of" | "in" | "class" | "extends" | "new" | "import" | "export" | "from"
                | "default" | "async" | "await" | "try" | "catch" | "finally" | "throw" | "switch"
                | "case" | "break" | "continue" | "type" | "interface" | "true" | "false" | "null"
                | "undefined"
        ),
        Lang::C => matches!(
            word,
            "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "break" | "continue"
                | "return" | "struct" | "class" | "enum" | "typedef" | "const" | "static" | "pub"
                | "func" | "package" | "import" | "public" | "private" | "void" | "var" | "new"
                | "null" | "nil" | "true" | "false" | "int" | "char" | "bool" | "float" | "double"
        ),
        Lang::Shell => matches!(
            word,
            "if" | "then" | "elif" | "else" | "fi" | "for" | "in" | "do" | "done" | "while"
                | "case" | "esac" | "function" | "return" | "export" | "local" | "echo" | "exit"
                | "true" | "false"
        ),
        Lang::Sql => matches!(
            word.to_ascii_uppercase().as_str(),
            "SELECT" | "FROM" | "WHERE" | "INSERT" | "INTO" | "VALUES" | "UPDATE" | "SET"
                | "DELETE" | "CREATE" | "TABLE" | "ALTER" | "DROP" | "JOIN" | "LEFT" | "RIGHT"
                | "INNER" | "ON" | "AND" | "OR" | "NOT" | "NULL" | "IS" | "AS" | "ORDER" | "BY"
                | "GROUP" | "LIMIT" | "OFFSET" | "INDEX" | "PRIMARY" | "KEY"
        ),
        Lang::Data => matches!(word, "true" | "false" | "null" | "True" | "False"),
    }
}

fn token_color(kind: Kind, outgoing: bool, light: bool) -> Color {
    if outgoing {
        return match kind {
            Kind::Plain => Color::from_rgb_u8(245, 245, 250),
            Kind::Keyword => Color::from_rgb_u8(255, 224, 150),
            Kind::String => Color::from_rgb_u8(184, 245, 198),
            Kind::Comment => Color::from_rgb_u8(205, 200, 225),
            Kind::Number => Color::from_rgb_u8(173, 226, 255),
            Kind::Type => Color::from_rgb_u8(255, 205, 225),
        };
    }
    if light {
        return match kind {
            Kind::Plain => Color::from_rgb_u8(31, 35, 40),
            Kind::Keyword => Color::from_rgb_u8(140, 50, 175),
            Kind::String => Color::from_rgb_u8(26, 127, 55),
            Kind::Comment => Color::from_rgb_u8(110, 119, 129),
            Kind::Number => Color::from_rgb_u8(5, 80, 174),
            Kind::Type => Color::from_rgb_u8(149, 56, 0),
        };
    }
    match kind {
        Kind::Plain => Color::from_rgb_u8(230, 237, 243),
        Kind::Keyword => Color::from_rgb_u8(255, 123, 114),
        Kind::String => Color::from_rgb_u8(126, 231, 135),
        Kind::Comment => Color::from_rgb_u8(139, 148, 158),
        Kind::Number => Color::from_rgb_u8(121, 192, 255),
        Kind::Type => Color::from_rgb_u8(255, 166, 87),
    }
}

fn push_tok(out: &mut Vec<(Kind, String)>, kind: Kind, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some((last_kind, last_text)) = out.last_mut()
        && *last_kind == kind
    {
        last_text.push_str(text);
        return;
    }
    out.push((kind, text.to_owned()));
}

fn tokenize_line(lang: Lang, line: &str) -> Vec<(Kind, String)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let hash_comment = matches!(lang, Lang::Python | Lang::Shell | Lang::Data);
    let slash_comment = matches!(lang, Lang::Rust | Lang::Js | Lang::C);
    let dash_comment = lang == Lang::Sql;

    while i < bytes.len() {
        let b = bytes[i];
        // Line comments.
        if (slash_comment && b == b'/' && bytes.get(i + 1) == Some(&b'/'))
            || (hash_comment && b == b'#')
            || (dash_comment && b == b'-' && bytes.get(i + 1) == Some(&b'-'))
        {
            push_tok(&mut out, Kind::Comment, &line[i..]);
            break;
        }
        // Quoted strings.
        if b == b'"' || b == b'\'' || (lang == Lang::Js && b == b'`') {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                i += 1;
                if c == quote {
                    break;
                }
            }
            push_tok(&mut out, Kind::String, &line[start..i]);
            continue;
        }
        // Numbers.
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            push_tok(&mut out, Kind::Number, &line[start..i]);
            continue;
        }
        // Identifiers / keywords / PascalCase types.
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let kind = if is_keyword(lang, word) {
                Kind::Keyword
            } else if word.len() > 1
                && word.as_bytes()[0].is_ascii_uppercase()
                && word.bytes().any(|c| c.is_ascii_lowercase())
                && lang != Lang::Sql
            {
                Kind::Type
            } else {
                Kind::Plain
            };
            push_tok(&mut out, kind, word);
            continue;
        }
        // Copy one UTF-8 character as plain punctuation/whitespace.
        let ch = line[i..].chars().next().unwrap_or(' ');
        let next = i + ch.len_utf8();
        push_tok(&mut out, Kind::Plain, &line[i..next]);
        i = next;
    }
    out
}

/// Returns highlighted rows for a short, known-language code block.
/// Returns an empty model when the language is unknown or the snippet is large
/// (so long blocks keep word wrapping in a single `Text`).
pub fn highlight_block(lang: &str, code: &str, outgoing: bool, light: bool) -> ModelRc<CodeLine> {
    let Some(kind) = detect(lang) else {
        return ModelRc::default();
    };
    if code.len() > MAX_BYTES {
        return ModelRc::default();
    }
    let lines: Vec<&str> = code.split('\n').collect();
    if lines.is_empty() || lines.len() > MAX_LINES {
        return ModelRc::default();
    }
    if lines.iter().any(|line| line.chars().count() > MAX_LINE_CHARS) {
        return ModelRc::default();
    }
    let rows: Vec<CodeLine> = lines
        .into_iter()
        .map(|line| {
            let tokens: Vec<CodeToken> = tokenize_line(kind, line.trim_end_matches('\r'))
                .into_iter()
                .map(|(tk, text)| CodeToken {
                    text: text.into(),
                    color: token_color(tk, outgoing, light),
                })
                .collect();
            CodeLine {
                tokens: ModelRc::new(VecModel::from(tokens)),
            }
        })
        .collect();
    ModelRc::new(VecModel::from(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn highlights_rust_tokens() {
        let model = highlight_block("rust", "let x: String = 42; // hi", false, false);
        assert_eq!(model.row_count(), 1);
        let row = model.row_data(0).unwrap();
        assert!(row.tokens.row_count() >= 5);
        assert_eq!(row.tokens.row_data(0).unwrap().text.as_str(), "let");
    }

    #[test]
    fn skips_unknown_or_wide_blocks() {
        assert_eq!(highlight_block("unknown", "let x = 1;", false, false).row_count(), 0);
        let wide = "a".repeat(MAX_LINE_CHARS + 1);
        assert_eq!(highlight_block("rust", &wide, false, false).row_count(), 0);
    }
}

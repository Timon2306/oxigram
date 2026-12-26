//! Colors for blocks of code. A small scanner, not a parser: it knows the
//! comments, strings and keywords of the languages people send in chats, which
//! is enough to read a snippet and costs no grammar files or regexes.

use std::ops::Range;

use i_slint_common::styled_text::{FormattedSpan, Style};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Comment,
    String,
    Number,
    Keyword,
    Function,
    /// A type, a `$variable` or an `@annotation`.
    Type,
}

struct Language {
    /// How the header calls it.
    title: &'static str,
    /// What people write after ```` ``` ````, in lower case.
    tags: &'static str,
    /// What starts a comment that ends with the line.
    line: &'static str,
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    /// Characters that start a name of the `Type` color.
    sigils: &'static str,
    keywords: &'static str,
    syntax: Syntax,
}

#[derive(Clone, Copy, PartialEq)]
enum Syntax {
    Code,
    /// Commands: the first word of each is a function.
    Shell,
    /// Names before `:` or `=` are keys.
    Data,
    Markup,
    Diff,
}

const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));

const fn language(title: &'static str, tags: &'static str, keywords: &'static str) -> Language {
    Language { title, tags, line: "//", block: C_BLOCK, quotes: "\"'", sigils: "", keywords, syntax: Syntax::Code }
}

const JS: &str = "async await break case catch class const continue debugger default delete do else export extends false finally for from function get if import in instanceof let new null of return set static super switch this throw true try typeof undefined var void while with yield";
const C: &str = "auto bool break case char const continue default do double else enum extern false float for goto if inline int long NULL register restrict return short signed sizeof static struct switch true typedef union unsigned void volatile while #include #define #ifdef #ifndef #if #else #elif #endif #pragma #undef";

static LANGUAGES: &[Language] = &[
    Language {
        quotes: "\"",
        ..language("Rust", "rust rs", "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize")
    },
    Language { quotes: "\"'`", sigils: "@", ..language("JavaScript", "javascript js jsx mjs cjs node", JS) },
    Language { quotes: "\"'`", sigils: "@", ..language("TypeScript", "typescript ts tsx", "abstract any as asserts bigint boolean declare enum implements infer interface is keyof module namespace never number object private protected public readonly satisfies string symbol type unknown") },
    Language { line: "#", block: None, sigils: "@", ..language("Python", "python py python3 py3", "and as assert async await break case class continue def del elif else except False finally for from global if import in is lambda match None nonlocal not or pass raise return self True try while with yield") },
    language("C", "c h", C),
    language("C++", "c++ cpp cc cxx hpp", "alignas and catch class concept const_cast consteval constexpr co_await co_return co_yield decltype delete dynamic_cast explicit final friend mutable namespace new noexcept not nullptr operator or override private protected public reinterpret_cast requires static_cast template this throw try typeid typename using virtual"),
    language("C#", "c# csharp cs", "abstract as async await base bool break byte case catch char class const continue decimal default delegate do double else enum event explicit false finally fixed float for foreach get if implicit in init int interface internal is lock long namespace new null object operator out override params private protected public readonly record ref return sealed set short static string struct switch this throw true try typeof uint ulong using var virtual void when where while yield"),
    Language { sigils: "@", ..language("Java", "java", "abstract assert boolean break byte case catch char class continue default do double else enum extends false final finally float for if implements import instanceof int interface long native new null package permits private protected public record return sealed short static super switch synchronized this throw throws transient true try var void volatile while yield") },
    Language { sigils: "@", ..language("Kotlin", "kotlin kt kts", "abstract as break by catch class companion constructor continue data do else enum false final finally for fun if import in init inline interface internal is it lateinit null object open operator out override package private protected public return sealed super suspend this throw true try typealias val var vararg when where while") },
    Language { sigils: "@", ..language("Swift", "swift", "as associatedtype async await break case catch class continue default defer deinit do else enum extension fallthrough false fileprivate final for func guard if import in init inout internal is lazy let mutating nil open override private protocol public repeat rethrows return self Self static struct subscript super switch throw throws true try typealias unowned var weak where while") },
    Language { quotes: "\"'`", ..language("Go", "go golang", "any bool break byte case chan const continue default defer else error fallthrough false float32 float64 for func go goto if import int int8 int16 int32 int64 interface iota map nil package range return rune select string struct switch true type uint uint8 uint16 uint32 uint64 uintptr var") },
    Language { sigils: "@", ..language("Dart", "dart flutter", "abstract as assert async await bool break case catch class const continue default do double dynamic else enum export extends extension external factory false final finally for get if implements import in int is late library mixin new null on part required return sealed set static super switch this throw true try typedef var void while with yield") },
    Language { sigils: "$", line: "// #", ..language("PHP", "php", "abstract and array as bool break callable case catch class clone const continue declare default do echo else elseif empty enum extends false final finally float fn for foreach function global if implements include instanceof int interface isset match namespace new null or print private protected public readonly require require_once return self static string switch this throw trait true try unset use void while yield") },
    Language { line: "#", block: None, sigils: "@", ..language("Ruby", "ruby rb", "alias and begin break case class def do else elsif end ensure extend false for if in include module next nil not or private protected public puts raise redo require rescue retry return self super then true unless until when while yield attr_reader attr_writer attr_accessor") },
    Language { line: "--", block: Some(("--[[", "]]")), ..language("Lua", "lua luau", "and break continue do else elseif end false for function goto if in local nil not or repeat return self then true until while") },
    Language { line: "-- #", quotes: "\"'`", ..language("SQL", "sql postgres postgresql psql mysql sqlite plpgsql", "add all alter and as asc begin between bigint boolean by cascade case check column commit conflict constraint create cross database default delete desc distinct do drop else end exists explain false foreign from full function group having if in index inner insert int integer into is join key left like limit not null numeric offset on or order outer over partition primary references returning right rollback select serial set table text then timestamp to transaction trigger true truncate union unique update using values varchar view when where with") },
    Language { line: "#", block: None, sigils: "$", syntax: Syntax::Shell, ..language("Shell", "shell sh bash zsh fish console terminal shell-session", "case do done elif else esac export fi for function if in local return select then until while sudo") },
    Language { line: "#", block: Some(("<#", "#>")), sigils: "$", syntax: Syntax::Shell, ..language("PowerShell", "powershell ps1 pwsh", "begin break catch continue do else elseif end exit filter finally for foreach function if in param process return switch throw try until while") },
    Language { line: "#", block: None, syntax: Syntax::Shell, ..language("Dockerfile", "dockerfile docker", "ADD ARG AS CMD COPY ENTRYPOINT ENV EXPOSE FROM HEALTHCHECK LABEL ONBUILD RUN SHELL STOPSIGNAL USER VOLUME WORKDIR") },
    Language { quotes: "\"", syntax: Syntax::Data, ..language("JSON", "json json5 jsonc", "true false null") },
    Language { line: "#", block: None, syntax: Syntax::Data, ..language("YAML", "yaml yml", "true false null yes no on off") },
    Language { line: "# ;", block: None, syntax: Syntax::Data, ..language("TOML", "toml", "true false") },
    Language { line: "# ;", block: None, syntax: Syntax::Data, ..language("INI", "ini conf cfg env dotenv properties", "true false yes no on off") },
    Language { line: "", sigils: "@", syntax: Syntax::Data, ..language("CSS", "css", "important inherit initial none auto unset") },
    Language { sigils: "@$", syntax: Syntax::Data, ..language("SCSS", "scss sass less", "important inherit initial none auto unset") },
    Language { line: "", block: Some(("<!--", "-->")), syntax: Syntax::Markup, ..language("HTML", "html htm vue svelte", "") },
    Language { line: "", block: Some(("<!--", "-->")), syntax: Syntax::Markup, ..language("XML", "xml svg xaml plist", "") },
    Language { line: "", block: None, quotes: "", syntax: Syntax::Diff, ..language("Diff", "diff patch", "") },
];

/// Languages that also have the keywords of another.
const EXTENDS: [(&str, &str); 2] = [("TypeScript", JS), ("C++", C)];

fn find(tag: &str) -> Option<&'static Language> {
    let tag = tag.trim().to_ascii_lowercase();
    LANGUAGES.iter().find(|l| l.tags.split(' ').any(|t| t == tag))
}

/// The name of a language for the header; one we do not know stays as sent.
pub fn title(tag: &str) -> &str {
    find(tag).map_or(tag.trim(), |l| l.title)
}

/// What gives a language away; "^" is the start of a line, "+" is enough alone.
static HINTS: [(&str, &[&str]); 19] = [
    ("js", &["+console.log(", "+document.", "+require(", "+===", "+^const ", "^let ", "^var ", "^import ", "^export ", " from '", " from \"", "=> ", "function ", "await "]),
    ("ts", &["+: string", "+: number", "+: boolean", "+: void", "+: Promise<", "+^interface ", "+ as const", "+^export type ", "+^import type ", "+^export interface "]),
    ("rust", &["+let mut ", "+println!(", "+^use std::", "+^#[derive(", "+: &str", "+: usize", "+: u8", "+: u32", "+: i32", "+: u64", "+&self", "+^impl ", "^fn ", "^pub ", "-> ", "::", ".unwrap()"]),
    ("go", &["+ := ", "+fmt.Print", "+err != nil", "+^import (", "^package ", "^func "]),
    ("python", &["+^print(", "+^elif ", "+in range(", "+__name__", "+^except ", "^def ", "^class ", "):\n", "^import ", "^from ", " import ", "self.", "None", "^if ", ":\n"]),
    ("php", &["+<?php", "+$this->", "^$", "echo ", "function ", " => "]),
    ("java", &["+public static void main", "+System.out.", "+^import java", "+@Override", "^public class ", "^private ", "^public ", " new ", "String "]),
    ("cs", &["+Console.Write", "+^using System", "+{ get; ", "^namespace ", "^public class ", "^public "]),
    ("kotlin", &["+^fun ", "+^data class ", "^val ", "^println(", "?: "]),
    ("swift", &["+^import SwiftUI", "+^import Foundation", "+^guard let ", "+: some View", "^func ", ") -> ", "^if let ", "^let "]),
    ("dart", &["+^import 'package:", "+Widget build(", "+^void main()", "^final "]),
    ("cpp", &["+std::", "+cout <<", "+#include <iostream>", "+#include <vector>", "+#include <string>", "+^using namespace ", "+^template <", "+^template<", "+int main("]),
    ("c", &["+^#include <", "+int main(", "^#define ", "^printf("]),
    ("ruby", &["+^puts ", "+ do |", "+^attr_accessor ", "+^require '", "^def ", "^end"]),
    ("lua", &["+^local function ", "^local ", " then\n", "^end", " .. ", "~= ", "^print("]),
    ("powershell", &["+Write-Host", "+Write-Output", "+$env:", "+Get-ChildItem", "+Get-Content", "+Get-Process", "+ -eq "]),
    ("sh", &["+^npm ", "+^npx ", "+^pnpm ", "+^yarn ", "+^git ", "+^sudo ", "+^cd ", "+^apt ", "+^docker ", "+^curl ", "+^pip ", "+^cargo ", "+^mkdir ", "+^ssh ", "+^chmod ", "+^systemctl ", "+^brew ", "+^echo ", "+^export PATH", "+^ls -", "; then\n", "^fi", "^done", "^$ "]),
    ("dockerfile", &["^FROM ", "^RUN ", "^COPY ", "^WORKDIR ", "^CMD ", "^ENTRYPOINT ", "^ENV "]),
    ("diff", &["+^diff --git ", "+^@@ -"]),
];

/// Guesses the language of code sent without one; "" when unsure, since wrong
/// colors are worse than none.
pub fn detect(code: &str) -> &'static str {
    let code = code.trim();
    let lines = || code.lines().map(str::trim).filter(|line| !line.is_empty());
    let (first, last) = (code.chars().next().unwrap_or(' '), code.chars().next_back().unwrap_or(' '));
    let lower = code.to_ascii_lowercase();

    // Data and markup go by their shape.
    if matches!((first, last), ('{', '}') | ('[', ']')) && code.contains('"') && !code.contains(';') && !code.contains("=>") {
        let keys = lines().filter(|line| line.starts_with('"') || line.starts_with("{\"") || line.starts_with("{ \"")).count();
        if keys > 0 && (code.contains("\":") || first == '[') {
            return "json";
        }
    }
    if let Some(shebang) = code.strip_prefix("#!").and_then(|rest| rest.lines().next()) {
        return [("python", "python"), ("node", "js"), ("ruby", "ruby")]
            .into_iter()
            .find_map(|(name, tag)| shebang.contains(name).then_some(tag))
            .unwrap_or("sh");
    }
    if lower.starts_with("<?xml") {
        return "xml";
    }
    if first == '<' && !lower.starts_with("<?php") && (lower.starts_with("<!doctype") || last == '>' && (code.contains("</") || code.contains("/>"))) {
        return "html";
    }
    let has = |words: &[&str]| words.iter().all(|w| lower.contains(w));
    let sql = [&["select ", " from "][..], &["insert into "], &["create table "], &["delete from "], &["alter table "], &["update ", " set "]];
    if sql.iter().any(|words| lower.starts_with(words[0]) && has(words)) {
        return "sql";
    }

    let count = |hint: &str| {
        let (weight, hint) = hint.strip_prefix('+').map_or((1, hint), |hint| (2, hint));
        let found = match hint.strip_prefix('^') {
            Some(start) => code.lines().any(|line| {
                line.trim_start().strip_prefix(start).is_some_and(|rest| {
                    // Whole words: not "endpoint" for "end".
                    !start.ends_with(char::is_alphanumeric) || !rest.starts_with(char::is_alphanumeric)
                })
            }),
            None => code.contains(hint),
        };
        if found { weight } else { 0 }
    };
    let mut best = ("", 1);
    let mut js = 0;
    for (tag, hints) in &HINTS {
        let mut score: i32 = hints.iter().map(|hint| count(hint)).sum();
        match *tag {
            "js" => js = score,
            // TypeScript is JavaScript with types.
            "ts" if score > 0 => score += js,
            _ => {}
        }
        if score > best.1 {
            best = (tag, score);
        }
    }

    // Declarations and settings look alike in many languages.
    let pair = |line: &str, by: &str| {
        line.split_once(by).is_some_and(|(key, _)| {
            key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-' || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
    };
    if best.1 < 3 && code.contains('{') && code.contains(';') && !code.contains(" = ") && !code.contains("interface ") {
        let parts = code.split(['{', '}', ';', '\n']).map(str::trim);
        let known = ["color", "margin", "padding", "display", "width", "height", "background", "border", "font", "position", "flex", "gap", "opacity", "transition", "--"];
        if parts.filter(|part| pair(part, ":")).any(|part| known.iter().any(|k| part.starts_with(k))) {
            return "css";
        }
    }
    if !best.0.is_empty() {
        return best.0;
    }
    let settings = || lines().filter(|line| !line.starts_with(['#', ';']));
    let table = |line: &str| line.starts_with('[') && line.ends_with(']');
    if settings().next().is_some_and(table) && settings().any(|l| pair(l.replace(" =", "=").as_str(), "=")) {
        return "toml";
    }
    let count = settings().count();
    if count > 0 && settings().all(|l| pair(l, "=") && l.starts_with(|c: char| c.is_ascii_uppercase())) {
        return "env";
    }
    let item = |line: &str| line.starts_with("- ") || pair(line, ": ") || line.ends_with(':') && pair(line, ":");
    if count > 1 && settings().all(item) && settings().any(|l| pair(l.trim_start_matches("- "), ":")) {
        return "yaml";
    }
    ""
}

/// Colors for the code at `range` of `text`. `dark` is for light text, that is
/// for the dark look and for blue bubbles.
pub fn colors(tag: &str, text: &str, range: Range<usize>, dark: bool) -> Vec<FormattedSpan> {
    let Some(language) = find(tag) else { return Vec::new() };
    let start = range.start;
    scan(language, &text[range])
        .into_iter()
        .map(|(r, token)| FormattedSpan { range: start + r.start..start + r.end, style: Style::Color(color(token, dark)) })
        .collect()
}

fn color(token: Token, dark: bool) -> u32 {
    let (on_dark, on_light) = match token {
        Token::Comment => (0xffa3b4c6, 0xff66717d),
        Token::String => (0xffb5e3a1, 0xff2f7a34),
        Token::Number => (0xffffc894, 0xffa64b00),
        Token::Keyword => (0xffe3bdff, 0xff8a35b8),
        Token::Function => (0xffa3d4ff, 0xff1f66c1),
        Token::Type => (0xfff5dc94, 0xff8a5d00),
    };
    if dark { on_dark } else { on_light }
}

fn scan(language: &Language, code: &str) -> Vec<(Range<usize>, Token)> {
    if language.syntax == Syntax::Diff {
        return scan_diff(code);
    }
    let (data, shell, markup) =
        (language.syntax == Syntax::Data, language.syntax == Syntax::Shell, language.syntax == Syntax::Markup);
    // CSS and commands have names with dashes, C and CSS ones with a hash.
    let dashes = data || shell || markup;
    let name_len = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_' || dashes && c == '-')).unwrap_or(s.len());
    let sql = language.title == "SQL";
    let is_keyword = |word: &str| {
        let has = |list: &str| list.split(' ').any(|k| k == word || sql && k.eq_ignore_ascii_case(word));
        has(language.keywords) || EXTENDS.iter().any(|(title, list)| *title == language.title && has(list))
    };

    let mut found = Vec::new();
    let mut in_tag = false;
    let mut at = 0;
    while let Some(c) = code[at..].chars().next() {
        let (before, rest) = code.split_at(at);
        let previous = before.chars().next_back().unwrap_or('\n');
        let line_end = rest.find('\n').unwrap_or(rest.len());
        let name = name_len(rest);

        let (len, token) = if let Some((_, close)) = language.block.filter(|(open, _)| rest.starts_with(open)) {
            (rest.find(close).map_or(rest.len(), |end| end + close.len()), Some(Token::Comment))
        } else if language.line.split(' ').any(|m| !m.is_empty() && rest.starts_with(m))
            // Not `$#`, `a#b` or, in a string without quotes, `http://`.
            && (previous.is_whitespace() || c == '/' && previous != ':' || c == '-')
        {
            (line_end, Some(Token::Comment))
        } else if markup && !in_tag {
            // Text up to the next tag, or the tag's name.
            let open = rest.len() - rest.trim_start_matches(['<', '/', '!', '?']).len();
            if c == '<' && rest[open..].starts_with(char::is_alphabetic) {
                in_tag = true;
                (open + name_len(&rest[open..]), Some(Token::Keyword))
            } else {
                (rest[c.len_utf8()..].find('<').map_or(rest.len(), |next| next + c.len_utf8()), None)
            }
        } else if language.quotes.contains(c) && !(data && previous.is_alphanumeric()) {
            let len = string_len(language, rest, c);
            let key = data && rest[len..].trim_start().starts_with(':');
            (len, Some(if key { Token::Function } else { Token::String }))
        } else if c == '\'' && language.title == "Rust" {
            // A character, or else a lifetime.
            let escaped = rest[1..].starts_with('\\');
            let mut inner = rest.char_indices().skip(if escaped { 3 } else { 2 });
            let close = if escaped { inner.find(|&(_, c)| c == '\'' || c == '\n') } else { inner.next() };
            match close.filter(|&(_, c)| c == '\'') {
                Some((end, _)) => (end + 1, Some(Token::String)),
                None => (1 + name_len(&rest[1..]), Some(Token::Type)),
            }
        } else if language.sigils.contains(c) && name_len(&rest[1..]) > 0 {
            (1 + name_len(&rest[1..]), Some(Token::Type))
        } else if c == '#' && name_len(&rest[1..]) > 0 {
            let len = 1 + name_len(&rest[1..]);
            let hex = data && rest[1..len].chars().all(|c| c.is_ascii_hexdigit());
            (len, if hex { Some(Token::Number) } else { is_keyword(&rest[..len]).then_some(Token::Keyword) })
        } else if c.is_ascii_digit() {
            // `1.5`, `0xff`, `10px`, but `1..5` is two numbers.
            let mut len = name;
            while rest[len..].starts_with('.') && rest[len + 1..].starts_with(|c: char| c.is_ascii_digit()) {
                len += 1 + name_len(&rest[len + 1..]);
            }
            (len, Some(Token::Number))
        } else if name > 0 && !rest.starts_with('-') {
            let (word, after) = rest.split_at(name);
            let next = after.trim_start_matches(' ');
            let first = || before.trim_end_matches([' ', '\t']).chars().next_back().is_none_or(|c| "\n|&;($".contains(c));
            let token = if markup {
                Some(Token::Function)
            } else if data && next.starts_with([':', '=']) && !before.trim_end().ends_with([':', '=']) {
                Some(Token::Function)
            } else if is_keyword(word) {
                Some(Token::Keyword)
            } else if !data && !shell && (next.starts_with('(') || after.starts_with("!(") || after.starts_with("![")) {
                Some(Token::Function)
            } else if shell && first() && !after.starts_with('=') {
                Some(Token::Function)
            } else if !data && !shell && !sql && c.is_uppercase() {
                Some(Token::Type)
            } else {
                None
            };
            (name, token)
        } else {
            in_tag &= c != '>';
            (c.len_utf8(), None)
        };

        if let Some(token) = token {
            found.push((at..at + len, token));
        }
        at += len;
    }
    found
}

/// The length of the string `rest` starts with, quotes included. One that is
/// never closed, or not in its line where it has to be, ends with the line.
fn string_len(language: &Language, rest: &str, quote: char) -> usize {
    let triple = &[quote as u8; 3];
    if rest.as_bytes().starts_with(triple) {
        return rest[3..].find(&rest[..3]).map_or(rest.len(), |end| end + 6);
    }
    let lines = quote == '`' || matches!(language.title, "Rust" | "PHP" | "SQL" | "Shell" | "PowerShell" | "HTML" | "XML");
    let mut escaped = false;
    for (at, c) in rest.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' if !lines => return at,
            _ if c == quote => return at + 1,
            _ => {}
        }
    }
    rest.find('\n').unwrap_or(rest.len())
}

fn scan_diff(code: &str) -> Vec<(Range<usize>, Token)> {
    let mut at = 0;
    let mut found = Vec::new();
    for line in code.split('\n') {
        let token = match line.as_bytes().first() {
            Some(b'+') => Some(Token::String),
            Some(b'-') => Some(Token::Number),
            Some(b'@') => Some(Token::Function),
            _ => None,
        };
        found.extend(token.map(|token| (at..at + line.len(), token)));
        at += line.len() + 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colored parts: c(omment), s(tring), n(umber), k(eyword),
    /// f(unction), t(ype).
    fn scanned(tag: &str, code: &str) -> String {
        let letter = |token| match token {
            Token::Comment => 'c',
            Token::String => 's',
            Token::Number => 'n',
            Token::Keyword => 'k',
            Token::Function => 'f',
            Token::Type => 't',
        };
        let parts = scan(find(tag).unwrap(), code);
        parts.into_iter().map(|(r, token)| format!("{}:{}", letter(token), &code[r])).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn colors_code() {
        assert_eq!(scanned("rs", "fn f<'a>(x: Vec<u8>) { g!('\\n', 'я', 1..2.5) } // é"), "k:fn t:'a t:Vec k:u8 f:g s:'\\n' s:'я' n:1 n:2.5 c:// é");
        assert_eq!(scanned("TS", "const a: string = `x\ny`; /* b */ f(\"\\\"\")"), "k:const k:string s:`x\ny` c:/* b */ f:f s:\"\\\"\"");
        assert_eq!(scanned("python", "@a\ndef b():\n  \"\"\"c\nd\"\"\"\n  x = 'e # f' # g"), "t:@a k:def f:b s:\"\"\"c\nd\"\"\" s:'e # f' c:# g");
        assert_eq!(scanned("c++", "#include <a>\nclass B {}; int x = 0xffu;"), "k:#include k:class t:B k:int n:0xffu");
        assert_eq!(scanned("sql", "SELECT a FROM b -- c"), "k:SELECT k:FROM c:-- c");
    }

    #[test]
    fn colors_commands_and_data() {
        assert_eq!(scanned("bash", "npm install # a\nA=1 echo \"$B\" | grep -v $C"), "f:npm c:# a n:1 s:\"$B\" f:grep t:$C");
        assert_eq!(scanned("json", "{\"a\": \"b\", \"c\": [1, true]}"), "f:\"a\" s:\"b\" f:\"c\" n:1 k:true");
        assert_eq!(scanned("yml", "url: http://a.b\nx: it's # c"), "f:url f:x c:# c");
        assert_eq!(scanned("css", ".a { color: #fff; margin: 10px }"), "f:color n:#fff f:margin n:10px");
        assert_eq!(scanned("html", "<!-- a --><a href=\"b\">it's 5</a>"), "c:<!-- a --> k:<a f:href s:\"b\" k:</a");
        assert_eq!(scanned("diff", "@@ 1\n-a\n+b\n c"), "f:@@ 1 n:-a s:+b");
    }

    #[test]
    fn guesses_the_language() {
        for (tag, code) in [
            ("rust", "fn main() {\n    println!(\"hi\");\n}"),
            ("rust", "pub fn a(x: &str) -> usize { x.len() }"),
            ("js", "const a = 1;\nconsole.log(a);"),
            ("js", "export default function App() { return null }\nimport x from './x'"),
            ("ts", "interface User { id: number }\nconst a: User = b;"),
            ("python", "def f(x):\n    return x"),
            ("python", "import os\nprint(os.name)"),
            ("python", "for i in range(3):\n    print(i)"),
            ("go", "func main() {\n\tx := 1\n}"),
            ("java", "public class A {\n  public static void main(String[] a) {}\n}"),
            ("cs", "using System;\nConsole.WriteLine(1);"),
            ("kotlin", "fun main() {\n  val a = 1\n}"),
            ("swift", "func f(a: Int) -> Int {\n  let b = a\n  return b\n}"),
            ("cpp", "#include <iostream>\nint main() { std::cout << 1; }"),
            ("c", "#include <stdio.h>\nint main(void) { return 0; }"),
            ("php", "<?php\necho 1;"),
            ("sh", "npm install && npm run build"),
            ("sh", "#!/bin/bash\nls"),
            ("sql", "SELECT * FROM users WHERE id = 1"),
            ("json", "{\"a\": 1, \"b\": [true]}"),
            ("html", "<div class=\"a\">b</div>"),
            ("css", ".card { color: #fff; padding: 8px; }"),
            ("yaml", "services:\n  web:\n    image: nginx"),
            ("toml", "[package]\nname = \"a\""),
            ("env", "PORT=3000\nHOST=a"),
            ("dockerfile", "FROM node:22\nRUN npm ci"),
            ("diff", "@@ -1 +1 @@\n-a\n+b"),
            ("lua", "local a = 1\nif a ~= 2 then\n  print(a)\nend"),
            ("ruby", "def a\n  puts 1\nend"),
            ("", "привет, как дела?"),
            ("", "error: file not found"),
            ("", "I import stuff from Germany"),
            ("", "[12:30] Вася: привет"),
            ("", "x = 5"),
            ("", ""),
        ] {
            assert_eq!(detect(code), tag, "{code}");
        }
        assert!(HINTS.iter().all(|(tag, _)| find(tag).is_some()));
    }

    /// Broken code must not panic or lose its place.
    #[test]
    fn survives_any_text() {
        let bits = ["'", "\"", "`", "\\", "<", "</", "é", "😀", "#", "$", "@", "/*", "--", "1.", "a", "\n", " ", "-", "\"\"\"", "!"];
        for language in LANGUAGES {
            for a in bits {
                for b in bits {
                    for c in bits {
                        let code = format!("{a}{b}{c}");
                        let mut at = 0;
                        for (r, _) in scan(language, &code) {
                            assert!(r.start >= at && r.end > r.start && code.is_char_boundary(r.end), "{} {code:?}", language.title);
                            at = r.end;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn titles_and_unknown_languages() {
        assert_eq!((title("rs"), title("Zig"), title("")), ("Rust", "Zig", ""));
        assert!(colors("zig", "const a = 1;", 0..12, true).is_empty());
    }
}

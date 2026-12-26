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

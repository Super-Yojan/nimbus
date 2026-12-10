use crate::markdown::escape_html;

#[derive(Clone, Copy)]
struct LangSpec {
    line_comment: Option<&'static str>,
    block_comment: bool,
    keywords: &'static [&'static str],
    types: &'static [&'static str],
}

const PYTHON: LangSpec = LangSpec {
    line_comment: Some("#"),
    block_comment: false,
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
        "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True",
        "try", "while", "with", "yield",
    ],
    types: &[
        "int", "float", "str", "bool", "list", "dict", "tuple", "set", "bytes", "self", "cls",
        "mx", "np", "torch",
    ],
};

const RUST: LangSpec = LangSpec {
    line_comment: Some("//"),
    block_comment: true,
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ],
    types: &[
        "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32",
        "i64", "i128", "isize", "f32", "f64", "String", "Vec", "Option", "Result", "Box", "Path",
        "PathBuf", "HashMap", "Some", "None", "Ok", "Err",
    ],
};

const JS_TS: LangSpec = LangSpec {
    line_comment: Some("//"),
    block_comment: true,
    keywords: &[
        "async", "await", "break", "case", "catch", "class", "const", "continue", "default",
        "delete", "do", "else", "export", "extends", "false", "finally", "for", "from", "function",
        "if", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "return",
        "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined",
        "var", "void", "while", "yield",
    ],
    types: &[
        "string", "number", "boolean", "any", "unknown", "never", "Array", "Promise", "Map", "Set",
        "Record", "Object", "Date", "Error", "console", "window", "document",
    ],
};

const C_METAL: LangSpec = LangSpec {
    line_comment: Some("//"),
    block_comment: true,
    keywords: &[
        "auto", "break", "case", "class", "const", "constexpr", "continue", "default", "device",
        "do", "else", "enum", "extern", "false", "for", "if", "inline", "kernel", "namespace",
        "new", "nullptr", "private", "public", "return", "sizeof", "static", "struct", "switch",
        "template", "thread", "threadgroup", "true", "typedef", "typename", "using", "virtual",
        "volatile", "while",
    ],
    types: &[
        "void", "bool", "char", "short", "int", "long", "float", "double", "half", "size_t",
        "uint", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "int32_t", "int64_t", "float2",
        "float4", "bfloat",
    ],
};

const SWIFT: LangSpec = LangSpec {
    line_comment: Some("//"),
    block_comment: true,
    keywords: &[
        "actor", "as", "async", "await", "break", "case", "catch", "class", "continue", "default",
        "defer", "do", "else", "enum", "extension", "false", "for", "func", "guard", "if",
        "import", "in", "init", "let", "nil", "private", "protocol", "public", "return", "self",
        "Self", "static", "struct", "switch", "throw", "throws", "true", "try", "var", "where",
        "while",
    ],
    types: &[
        "Int", "Float", "Double", "Bool", "String", "Array", "Dictionary", "Set", "Optional",
        "Void", "MLXArray",
    ],
};

const BASH: LangSpec = LangSpec {
    line_comment: Some("#"),
    block_comment: false,
    keywords: &[
        "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "case", "esac",
        "function", "export", "local", "return", "exit", "echo", "cd", "mkdir", "rm", "cp", "mv",
        "curl", "cargo", "git",
    ],
    types: &[],
};

const TOML_JSON: LangSpec = LangSpec {
    line_comment: Some("#"),
    block_comment: false,
    keywords: &["true", "false", "null"],
    types: &[],
};

fn spec_for_lang(lang: &str) -> Option<LangSpec> {
    match lang.to_ascii_lowercase().as_str() {
        "py" | "python" => Some(PYTHON),
        "rs" | "rust" => Some(RUST),
        "js" | "javascript" | "ts" | "typescript" | "jsx" | "tsx" => Some(JS_TS),
        "c" | "cpp" | "c++" | "h" | "hpp" | "metal" | "cuda" => Some(C_METAL),
        "swift" => Some(SWIFT),
        "sh" | "bash" | "zsh" | "shell" => Some(BASH),
        "toml" | "json" | "yaml" | "yml" => Some(TOML_JSON),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    Function,
    Type,
    String,
    Number,
    Comment,
    Operator,
}

impl TokenKind {
    fn css_class(self) -> &'static str {
        match self {
            TokenKind::Keyword => "tok-kw",
            TokenKind::Function => "tok-fn",
            TokenKind::Type => "tok-type",
            TokenKind::String => "tok-str",
            TokenKind::Number => "tok-num",
            TokenKind::Comment => "tok-com",
            TokenKind::Operator => "tok-op",
        }
    }
}

pub fn tokenize(lang: &str, code: &str) -> Vec<(usize, usize, TokenKind)> {
    let Some(spec) = spec_for_lang(lang) else {
        return Vec::new();
    };

    let chars: Vec<(usize, char)> = code.char_indices().collect();
    let len = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;

    let byte_end = |idx: usize| -> usize {
        if idx < len {
            chars[idx].0
        } else {
            code.len()
        }
    };

    while i < len {
        // Line comment
        if let Some(prefix) = spec.line_comment {
            if matches_str_indexed(&chars, i, prefix) {
                let start = chars[i].0;
                while i < len && chars[i].1 != '\n' {
                    i += 1;
                }
                tokens.push((start, byte_end(i), TokenKind::Comment));
                continue;
            }
        }

        // Block comment /* ... */
        if spec.block_comment && matches_str_indexed(&chars, i, "/*") {
            let start = chars[i].0;
            i += 2;
            while i + 1 < len && !(chars[i].1 == '*' && chars[i + 1].1 == '/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            tokens.push((start, byte_end(i), TokenKind::Comment));
            continue;
        }

        // String literals ('...', "...", `...`)
        if matches!(chars[i].1, '"' | '\'' | '`') {
            let quote = chars[i].1;
            let start = chars[i].0;
            i += 1;
            while i < len {
                if chars[i].1 == '\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if chars[i].1 == quote {
                    i += 1;
                    break;
                }
                if chars[i].1 == '\n' && quote != '`' {
                    break;
                }
                i += 1;
            }
            tokens.push((start, byte_end(i), TokenKind::String));
            continue;
        }

        // Numbers
        if chars[i].1.is_ascii_digit() {
            let start = chars[i].0;
            while i < len
                && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '.' || chars[i].1 == '_')
            {
                i += 1;
            }
            tokens.push((start, byte_end(i), TokenKind::Number));
            continue;
        }

        // Identifiers, keywords, types, and function calls
        if chars[i].1.is_ascii_alphabetic() || chars[i].1 == '_' {
            let start = chars[i].0;
            while i < len && (chars[i].1.is_ascii_alphanumeric() || chars[i].1 == '_') {
                i += 1;
            }
            let end = byte_end(i);
            let word = &code[start..end];

            let mut look = i;
            while look < len && chars[look].1 == ' ' {
                look += 1;
            }
            let is_call = look < len && chars[look].1 == '(';

            if spec.keywords.contains(&word) {
                tokens.push((start, end, TokenKind::Keyword));
            } else if spec.types.contains(&word) {
                tokens.push((start, end, TokenKind::Type));
            } else if is_call {
                tokens.push((start, end, TokenKind::Function));
            }
            continue;
        }

        // Operators
        if matches!(
            chars[i].1,
            '=' | '+' | '-' | '*' | '/' | '%' | '<' | '>' | '!' | '&' | '|' | '^' | ':'
        ) {
            let start = chars[i].0;
            i += 1;
            tokens.push((start, byte_end(i), TokenKind::Operator));
            continue;
        }

        i += 1;
    }

    tokens
}

pub fn highlight_code(lang: &str, code: &str) -> String {
    let tokens = tokenize(lang, code);
    if tokens.is_empty() {
        return escape_html(code);
    }

    let mut out = String::with_capacity(code.len() * 2);
    let mut cursor = 0;
    for (start, end, kind) in tokens {
        if start > cursor {
            out.push_str(&escape_html(&code[cursor..start]));
        }
        push_span(&mut out, kind.css_class(), &code[start..end]);
        cursor = end;
    }
    if cursor < code.len() {
        out.push_str(&escape_html(&code[cursor..]));
    }
    out
}

fn matches_str_indexed(chars: &[(usize, char)], idx: usize, s: &str) -> bool {
    let mut offset = 0;
    for target in s.chars() {
        if idx + offset >= chars.len() || chars[idx + offset].1 != target {
            return false;
        }
        offset += 1;
    }
    true
}

fn push_span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape_html(text));
    out.push_str("</span>");
}

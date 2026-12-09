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

pub fn highlight_code(lang: &str, code: &str) -> String {
    let Some(spec) = spec_for_lang(lang) else {
        return escape_html(code);
    };

    let chars: Vec<char> = code.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(code.len() * 2);
    let mut i = 0;

    while i < len {
        // Line comment
        if let Some(prefix) = spec.line_comment {
            if matches_str(&chars, i, prefix) {
                let start = i;
                while i < len && chars[i] != '\n' {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                push_span(&mut out, "tok-com", &text);
                continue;
            }
        }

        // Block comment /* ... */
        if spec.block_comment && matches_str(&chars, i, "/*") {
            let start = i;
            i += 2;
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            let text: String = chars[start..i].iter().collect();
            push_span(&mut out, "tok-com", &text);
            continue;
        }

        // String literals ('...', "...", `...`)
        if chars[i] == '"' || chars[i] == '\'' || chars[i] == '`' {
            let quote = chars[i];
            let start = i;
            i += 1;
            while i < len {
                if chars[i] == '\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                if chars[i] == '\n' && quote != '`' {
                    break;
                }
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            push_span(&mut out, "tok-str", &text);
            continue;
        }

        // Numbers (including negative sign? handled as op + num, decimals, hex)
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < len
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            push_span(&mut out, "tok-num", &text);
            continue;
        }

        // Identifiers, keywords, types, and function calls
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let start = i;
            while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();

            // Peek ahead for function call `foo(`
            let mut look = i;
            while look < len && chars[look] == ' ' {
                look += 1;
            }
            let is_call = look < len && chars[look] == '(';

            if spec.keywords.contains(&word.as_str()) {
                push_span(&mut out, "tok-kw", &word);
            } else if spec.types.contains(&word.as_str()) {
                push_span(&mut out, "tok-type", &word);
            } else if is_call {
                push_span(&mut out, "tok-fn", &word);
            } else {
                out.push_str(&escape_html(&word));
            }
            continue;
        }

        // Operators
        if matches!(
            chars[i],
            '=' | '+' | '-' | '*' | '/' | '%' | '<' | '>' | '!' | '&' | '|' | '^' | ':'
        ) {
            let mut s = String::new();
            s.push(chars[i]);
            push_span(&mut out, "tok-op", &s);
            i += 1;
            continue;
        }

        match chars[i] {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
        i += 1;
    }

    out
}

fn matches_str(chars: &[char], idx: usize, s: &str) -> bool {
    let target: Vec<char> = s.chars().collect();
    if idx + target.len() > chars.len() {
        return false;
    }
    chars[idx..idx + target.len()] == target[..]
}

fn push_span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape_html(text));
    out.push_str("</span>");
}

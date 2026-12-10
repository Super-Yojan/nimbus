pub const MARKDOWN_SVG: &[u8] = include_bytes!("../assets/devicons/markdown.svg");

pub fn svg_for_lang(lang: &str) -> Option<&'static [u8]> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "py" | "python" => Some(include_bytes!("../assets/devicons/python.svg")),
        "rs" | "rust" => Some(include_bytes!("../assets/devicons/rust.svg")),
        "js" | "javascript" | "jsx" => Some(include_bytes!("../assets/devicons/javascript.svg")),
        "ts" | "typescript" | "tsx" => Some(include_bytes!("../assets/devicons/typescript.svg")),
        "c" | "h" => Some(include_bytes!("../assets/devicons/c.svg")),
        "cpp" | "c++" | "hpp" => Some(include_bytes!("../assets/devicons/cplusplus.svg")),
        "swift" => Some(include_bytes!("../assets/devicons/swift.svg")),
        "sh" | "bash" | "zsh" | "shell" => Some(include_bytes!("../assets/devicons/bash.svg")),
        "go" | "golang" => Some(include_bytes!("../assets/devicons/go.svg")),
        "java" => Some(include_bytes!("../assets/devicons/java.svg")),
        "html" | "htm" => Some(include_bytes!("../assets/devicons/html5.svg")),
        "css" => Some(include_bytes!("../assets/devicons/css3.svg")),
        "json" => Some(include_bytes!("../assets/devicons/json.svg")),
        "yaml" | "yml" => Some(include_bytes!("../assets/devicons/yaml.svg")),
        "docker" | "dockerfile" => Some(include_bytes!("../assets/devicons/docker.svg")),
        "sql" => Some(include_bytes!("../assets/devicons/sql.svg")),
        "zig" => Some(include_bytes!("../assets/devicons/zig.svg")),
        "lua" => Some(include_bytes!("../assets/devicons/lua.svg")),
        "md" | "markdown" => Some(MARKDOWN_SVG),
        "apple" | "metal" => Some(include_bytes!("../assets/devicons/apple.svg")),
        _ => None,
    }
}

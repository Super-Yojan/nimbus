/// Converts common LaTeX math notation into readable Unicode typography for
/// native GUI previews (while the compiled HTML site renders full KaTeX).
pub fn latex_to_unicode(input: &str) -> String {
    let chars: Vec<char> = input.trim().chars().collect();
    let mut out = String::new();
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                if !chars[i].is_ascii_alphabetic() {
                    match chars[i] {
                        '\\' => out.push('\n'),
                        ',' | ';' | ':' | ' ' | '!' => out.push(' '),
                        '{' | '}' | '%' | '$' | '_' | '&' | '#' => out.push(chars[i]),
                        other => out.push(other),
                    }
                    i += 1;
                    continue;
                }
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let cmd: String = chars[start..i].iter().collect();
                match cmd.as_str() {
                    "frac" | "dfrac" | "tfrac" => {
                        let (num, next) = take_group(&chars, i);
                        let (den, next2) = take_group(&chars, next);
                        let n_str = latex_to_unicode(&num);
                        let d_str = latex_to_unicode(&den);
                        let n_wrap = if needs_parens(&n_str) {
                            format!("({n_str})")
                        } else {
                            n_str
                        };
                        let d_wrap = if needs_parens(&d_str) {
                            format!("({d_str})")
                        } else {
                            d_str
                        };
                        out.push_str(&format!("{n_wrap} / {d_wrap}"));
                        i = next2;
                    }
                    "sqrt" => {
                        if i < chars.len() && chars[i] == '[' {
                            let (root, next) = take_bracket(&chars, i);
                            let (body, next2) = take_group(&chars, next);
                            out.push_str(&to_superscript(&latex_to_unicode(&root)));
                            out.push('√');
                            out.push('(');
                            out.push_str(&latex_to_unicode(&body));
                            out.push(')');
                            i = next2;
                        } else {
                            let (body, next) = take_group(&chars, i);
                            out.push('√');
                            let inner = latex_to_unicode(&body);
                            if inner.chars().count() == 1 {
                                out.push_str(&inner);
                            } else {
                                out.push('(');
                                out.push_str(&inner);
                                out.push(')');
                            }
                            i = next;
                        }
                    }
                    "text" | "textrm" | "mathrm" | "mathbf" | "mathit" | "mathcal" | "mathbb"
                    | "operatorname" => {
                        let (body, next) = take_group(&chars, i);
                        if cmd == "mathbb" {
                            out.push_str(&blackboard(&body));
                        } else {
                            out.push_str(&body);
                        }
                        i = next;
                    }
                    "hat" | "bar" | "vec" | "tilde" | "dot" => {
                        let (body, next) = take_group(&chars, i);
                        let inner = latex_to_unicode(&body);
                        let combining = match cmd.as_str() {
                            "hat" => '\u{0302}',
                            "bar" => '\u{0304}',
                            "vec" => '\u{20D7}',
                            "tilde" => '\u{0303}',
                            _ => '\u{0307}',
                        };
                        out.push_str(&inner);
                        out.push(combining);
                        i = next;
                    }
                    "left" | "right" | "big" | "Big" | "bigg" | "Bigg" | "displaystyle" => {}
                    "quad" => out.push_str("  "),
                    "qquad" => out.push_str("    "),
                    other => {
                        if let Some(sym) = latex_symbol(other) {
                            out.push_str(sym);
                        } else {
                            out.push_str(other);
                        }
                    }
                }
            }
            '^' => {
                i += 1;
                let (grp, next) = take_group(&chars, i);
                let inner = latex_to_unicode(&grp);
                let sup = to_superscript(&inner);
                if sup.is_empty() {
                    out.push('^');
                    out.push_str(&inner);
                } else {
                    out.push_str(&sup);
                }
                i = next;
            }
            '_' => {
                i += 1;
                let (grp, next) = take_group(&chars, i);
                let inner = latex_to_unicode(&grp);
                let sub = to_subscript(&inner);
                if sub.is_empty() {
                    out.push('_');
                    out.push_str(&inner);
                } else {
                    out.push_str(&sub);
                }
                i = next;
            }
            '{' | '}' => {
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }

    out
}

fn take_group(chars: &[char], mut i: usize) -> (String, usize) {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i >= chars.len() {
        return (String::new(), i);
    }
    if chars[i] == '{' {
        i += 1;
        let start = i;
        let mut depth = 1usize;
        while i < chars.len() && depth > 0 {
            match chars[i] {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth > 0 {
                i += 1;
            }
        }
        let body: String = chars[start..i].iter().collect();
        if i < chars.len() && chars[i] == '}' {
            i += 1;
        }
        (body, i)
    } else if chars[i] == '\\' {
        let start = i;
        i += 1;
        while i < chars.len() && chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        (chars[start..i].iter().collect(), i)
    } else {
        (chars[i].to_string(), i + 1)
    }
}

fn take_bracket(chars: &[char], mut i: usize) -> (String, usize) {
    if i >= chars.len() || chars[i] != '[' {
        return (String::new(), i);
    }
    i += 1;
    let start = i;
    while i < chars.len() && chars[i] != ']' {
        i += 1;
    }
    let body: String = chars[start..i].iter().collect();
    if i < chars.len() && chars[i] == ']' {
        i += 1;
    }
    (body, i)
}

fn needs_parens(s: &str) -> bool {
    s.contains(' ') || s.contains('+') || s.contains('-') || s.contains('/')
}

fn blackboard(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'R' => 'ℝ',
            'N' => 'ℕ',
            'Z' => 'ℤ',
            'Q' => 'ℚ',
            'C' => 'ℂ',
            'E' => '𝔼',
            'P' => 'ℙ',
            other => other,
        })
        .collect()
}

fn to_superscript(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'a' => 'ᵃ',
            'b' => 'ᵇ',
            'c' => 'ᶜ',
            'd' => 'ᵈ',
            'e' => 'ᵉ',
            'f' => 'ᶠ',
            'g' => 'ᵍ',
            'h' => 'ʰ',
            'i' => 'ⁱ',
            'j' => 'ʲ',
            'k' => 'ᵏ',
            'l' => 'ˡ',
            'm' => 'ᵐ',
            'n' => 'ⁿ',
            'o' => 'ᵒ',
            'p' => 'ᵖ',
            'r' => 'ʳ',
            's' => 'ˢ',
            't' => 'ᵗ',
            'u' => 'ᵘ',
            'v' => 'ᵛ',
            'w' => 'ʷ',
            'x' => 'ˣ',
            'y' => 'ʸ',
            'z' => 'ᶻ',
            'A' => 'ᴬ',
            'B' => 'ᴮ',
            'D' => 'ᴰ',
            'E' => 'ᴱ',
            'G' => 'ᴳ',
            'H' => 'ᴴ',
            'I' => 'ᴵ',
            'J' => 'ᴶ',
            'K' => 'ᴷ',
            'L' => 'ᴸ',
            'M' => 'ᴹ',
            'N' => 'ᴺ',
            'O' => 'ᴼ',
            'P' => 'ᴾ',
            'R' => 'ᴿ',
            'T' => 'ᵀ',
            'U' => 'ᵁ',
            'V' => 'ⱽ',
            'W' => 'ᵂ',
            ' ' => ' ',
            _ => return String::new(),
        };
        out.push(mapped);
    }
    out
}

fn to_subscript(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            ' ' => ' ',
            _ => return String::new(),
        };
        out.push(mapped);
    }
    out
}

fn latex_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Greek lowercase
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" | "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Greek uppercase
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Operators & relations
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "iint" => "∬",
        "oint" => "∮",
        "infty" => "∞",
        "partial" => "∂",
        "nabla" => "∇",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "cdot" => "·",
        "cdots" | "dots" => "⋯",
        "ldots" => "…",
        "div" => "÷",
        "neq" | "ne" => "≠",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "propto" => "∝",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦",
        "in" => "∈",
        "notin" => "∉",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "forall" => "∀",
        "exists" => "∃",
        "neg" | "lnot" => "¬",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "oplus" => "⊕",
        "otimes" => "⊗",
        "perp" => "⊥",
        "parallel" => "∥",
        "angle" => "∠",
        "degree" => "°",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "ell" => "ℓ",
        "hbar" => "ℏ",
        "softmax" => "softmax",
        "log" => "log",
        "ln" => "ln",
        "exp" => "exp",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "lim" => "lim",
        "max" => "max",
        "min" => "min",
        "arg" => "arg",
        "det" => "det",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_attention_formula_cleanly() {
        let out = latex_to_unicode(r"\text{Attention}(Q, K, V) = \text{softmax}\left(\frac{Q K^T}{\sqrt{d_k}}\right) V");
        assert!(out.contains("Attention(Q, K, V)"));
        assert!(out.contains("Kᵀ"));
        assert!(out.contains("√(dₖ)"));
    }

    #[test]
    fn converts_greek_and_operators() {
        assert_eq!(latex_to_unicode(r"\sum_{i=1}^{n} \alpha_i \leq \infty"), "∑ᵢ₌₁ⁿ αᵢ ≤ ∞");
        assert_eq!(latex_to_unicode(r"\sum_{\text{hello}}^{hi}"), "∑ₕₑₗₗₒʰⁱ");
    }
}

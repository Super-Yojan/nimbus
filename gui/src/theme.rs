use rune::{Color, TextStyle};

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    rgba(r, g, b, 1.0)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

// Surface & backdrop colors
pub const BG: Color = rgb(0xE6, 0xE4, 0xCD);
pub const GLASS_TINT: Color = rgba(0xE6, 0xE4, 0xCD, 0.90);
pub const SCRIM: Color = rgba(0, 0, 0, 0.18);
pub const TRANSPARENT: Color = Color::TRANSPARENT;

// Typography & chrome colors
pub const INK: Color = rgb(0, 0, 0);
pub const HEADING_3: Color = rgb(82, 82, 82);
pub const MUTED: Color = rgb(104, 101, 86);
pub const FAINT: Color = rgb(146, 142, 124);
pub const ACCENT: Color = rgb(217, 72, 59);
pub const ACCENT_LINE: Color = rgb(239, 154, 154);
pub const PUBLIC_DOT: Color = rgb(16, 185, 129);
pub const CODE_BG: Color = rgb(238, 236, 217);
pub const CODE_HDR: Color = rgb(221, 219, 194);
pub const BORDER: Color = rgb(196, 193, 168);
pub const BORDER_SOFT: Color = rgb(210, 207, 184);
pub const DANGER: Color = rgb(220, 38, 38);

// Wiki links: published target, private target (publishes as plain text), missing target
pub const LINK: Color = rgb(0x2b, 0x5b, 0x84);
pub const LINK_LINE: Color = rgba(0x2b, 0x5b, 0x84, 0.45);
pub const LINK_PRIVATE: Color = rgb(104, 101, 86);
pub const LINK_PRIVATE_LINE: Color = rgba(104, 101, 86, 0.35);
pub const LINK_MISSING_LINE: Color = rgba(220, 38, 38, 0.45);

// Syntax highlighting colors
pub const TOK_KW: Color = rgb(0x9f, 0x3a, 0x47);
pub const TOK_FN: Color = rgb(0x2b, 0x5b, 0x84);
pub const TOK_TYPE: Color = rgb(0x3d, 0x6b, 0x66);
pub const TOK_STR: Color = rgb(0x3f, 0x7a, 0x5a);
pub const TOK_NUM: Color = rgb(0x8c, 0x5a, 0x2b);
pub const TOK_COM: Color = rgb(0x8a, 0x8f, 0x98);
pub const TOK_OP: Color = rgb(0x64, 0x74, 0x8b);

// Shared typography tokens
pub const FONT_FAMILY: &str = "OpenMono Nerd";

pub fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

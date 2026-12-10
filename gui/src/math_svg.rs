use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use latex_rust::{Color, Dim, MathFont, MathStyle, SvgOptions, layout_with_em_size_pt, parse, render_svg_with_metrics};

#[derive(Clone)]
pub struct RenderedMathSvg {
    pub bytes: Arc<[u8]>,
    pub width: f32,
    pub height: f32,
}

static MATH_FONT: OnceLock<Option<MathFont>> = OnceLock::new();
static SVG_CACHE: OnceLock<Mutex<HashMap<(String, bool), Option<RenderedMathSvg>>>> = OnceLock::new();

fn font() -> Option<&'static MathFont> {
    MATH_FONT
        .get_or_init(|| MathFont::stix_two_math().ok())
        .as_ref()
}

/// Renders a LaTeX math expression to a self-contained SVG sized to match
/// Nimbus's 13.5px body font, caching the result by `(latex, display)`.
pub fn render_latex_svg(latex: &str, display: bool) -> Option<RenderedMathSvg> {
    let key = (latex.trim().to_string(), display);
    if key.0.is_empty() {
        return None;
    }

    let cache = SVG_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let rendered = render_uncached(&key.0, display);

    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 256 {
            guard.clear();
        }
        guard.insert(key, rendered.clone());
    }

    rendered
}

fn render_uncached(latex: &str, display: bool) -> Option<RenderedMathSvg> {
    let font = font()?;
    let ast = parse(latex).ok()?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    // Match Nimbus's 13.5px body font size (27 / 2 = 13.5)
    let em_size = Dim::ratio(27, 2);
    let mut options = SvgOptions::new();
    options.font_size_pt = em_size.clone();
    options.color = Color::rgb(0, 0, 0);
    options.display = display;

    let tree = layout_with_em_size_pt(&ast, font, style, &em_size).ok()?;
    let img = render_svg_with_metrics(&tree, font, &options).ok()?;
    let width = img.width_pt.to_svg_string().parse::<f32>().ok()?;
    let height = img.height_pt.to_svg_string().parse::<f32>().ok()?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    Some(RenderedMathSvg {
        bytes: Arc::from(img.svg.into_bytes()),
        width,
        height,
    })
}

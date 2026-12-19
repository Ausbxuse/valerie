//! A figure's picture as iter-864 made it: ratex (KaTeX-faithful math, glyphs as paths),
//! mermaid-rs-renderer (Mermaid) and layout-rs (Graphviz dot) write SVG in the text colour;
//! resvg rasterises it (`viewers::picture::svg_rgba`). Runs off the UI thread.

use std::sync::{Arc, OnceLock};

use gpui::RenderImage;
use resvg::usvg::{self, fontdb};

use crate::agents::prose::FigKind;
use crate::viewers::picture::{bgra, svg_rgba};

/// A picture's size in px; `depth` reaches below the text baseline (inline math).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigSize {
    pub w: f32,
    pub h: f32,
    pub depth: f32,
}

/// Formulas are set this many px to the em (iter-864's 1.1 em over its 16 px text).
const MATH_EM: f64 = 17.5;
/// Larger pictures are refused (the GPU's texture limit).
const MAX_SIDE: f32 = 8192.0;

/// Figure `src` drawn `scale` device px a px in colour `fg` (0xRRGGBB), and its size in px.
pub fn render(
    kind: FigKind,
    src: &str,
    fg: u32,
    scale: f32,
) -> Result<(Arc<RenderImage>, FigSize), String> {
    let (svg, size) = match kind {
        FigKind::Math { display } => math(src, fg, display).map(|(s, z)| (s, Some(z)))?,
        FigKind::Mermaid => (mermaid(src, fg)?, None),
        FigKind::Dot => (dot(src, fg)?, None),
    };
    let opt = usvg::Options {
        fontdb: fonts(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &opt).map_err(|e| format!("svg: {e}"))?;
    let size = size.unwrap_or_else(|| FigSize {
        w: tree.size().width(),
        h: tree.size().height(),
        depth: 0.0,
    });
    if size.w * scale > MAX_SIDE || size.h * scale > MAX_SIDE {
        return Err(format!("figure too large ({}x{})", size.w, size.h));
    }
    let k = size.w * scale / tree.size().width();
    Ok((bgra(svg_rgba(&tree, k)?), size))
}

fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xff_ffff)
}

fn math(src: &str, fg: u32, display: bool) -> Result<(String, FigSize), String> {
    use ratex_layout::{LayoutOptions, layout, to_display_list};
    use ratex_types::{color::Color, math_style::MathStyle};
    let ast = ratex_parser::parser::parse(src).map_err(|e| format!("tex: {e}"))?;
    let color = Color::parse(&hex(fg)).ok_or("colour")?;
    let style = match display {
        true => MathStyle::Display,
        false => MathStyle::Text,
    };
    let opts = LayoutOptions::default().with_style(style).with_color(color);
    let dl = to_display_list(&layout(&ast, &opts));
    let (w, h, d) = (dl.width * MATH_EM, dl.height * MATH_EM, dl.depth * MATH_EM);
    if w <= 0.0 || h + d <= 0.0 {
        return Err("empty formula".into());
    }
    let so = ratex_svg::SvgOptions {
        font_size: MATH_EM,
        padding: 0.0,
        stroke_width: 1.0,
        embed_glyphs: true,
        font_dir: String::new(),
    };
    let size = FigSize {
        w: w as f32,
        h: (h + d) as f32,
        depth: d as f32,
    };
    Ok((ratex_svg::render_to_svg(&dl, &so), size))
}

fn mermaid(src: &str, fg: u32) -> Result<String, String> {
    use mermaid_rs_renderer::{RenderOptions, Theme};
    let fgs = hex(fg);
    let mut t = if light(fg) {
        Theme::dark()
    } else {
        Theme::modern()
    };
    t.background = "transparent".into();
    for c in [
        &mut t.text_color,
        &mut t.primary_text_color,
        &mut t.pie_title_text_color,
        &mut t.pie_legend_text_color,
    ] {
        *c = fgs.clone();
    }
    // measured (by the renderer) and drawn (by resvg) in the same face
    t.font_family = "DejaVu Sans, sans-serif".into();
    let opts = RenderOptions {
        theme: t,
        ..RenderOptions::default()
    };
    mermaid_rs_renderer::render_with_options(src, opts).map_err(|e| format!("mermaid: {e}"))
}

fn dot(src: &str, fg: u32) -> Result<String, String> {
    use dot_layout::backends::svg::SVGWriter;
    use dot_layout::gv::{DotParser, GraphBuilder};
    let g = DotParser::new(src)
        .process()
        .map_err(|e| format!("dot: {e}"))?;
    let mut gb = GraphBuilder::new();
    gb.visit_graph(&g);
    let mut vg = gb.get();
    let mut w = SVGWriter::new();
    vg.do_it(false, false, false, &mut w);
    // layout-rs draws black on white: recolour, text included
    let fgs = hex(fg);
    let s = w
        .finalize()
        .replace("#000000ff", &fgs)
        .replace("#ffffffff", "none")
        .replace(
            "font-family: Times, serif",
            "font-family: 'DejaVu Sans', sans-serif",
        );
    let at = s
        .find("<svg")
        .and_then(|i| s[i..].find('>').map(|j| i + j + 1))
        .unwrap_or(0);
    let style = format!("<style>text {{ fill: {fgs}; }}</style>");
    Ok(format!("{}{style}{}", &s[..at], &s[at..]))
}

/// A light text colour: the theme is dark.
fn light(fg: u32) -> bool {
    let (r, g, b) = ((fg >> 16) & 255, (fg >> 8) & 255, fg & 255);
    (r * 299 + g * 587 + b * 114) / 1000 > 128
}

/// The faces diagrams' `<text>` is drawn in (loaded once).
fn fonts() -> Arc<fontdb::Database> {
    static DB: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db.set_sans_serif_family("DejaVu Sans");
        db.set_serif_family("DejaVu Serif");
        Arc::new(db)
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::{FigKind, render};

    #[test]
    fn each_kind_renders_and_bad_source_fails() {
        let math = FigKind::Math { display: false };
        let (_, one) = render(math, "E = mc^2", 0xffffff, 2.0).expect("math");
        assert!(one.w > 20.0 && one.h > 8.0, "{one:?}");
        let rows = "\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}";
        let (_, two) = render(math, rows, 0, 1.0).expect("aligned");
        assert!(two.h > 1.5 * one.h, "{two:?} vs {one:?}");
        assert!(render(FigKind::Mermaid, "graph TD\nA-->B", 0, 1.0).is_ok());
        assert!(render(FigKind::Dot, "digraph { a -> b }", 0, 1.0).is_ok());
        assert!(render(math, "\\frac{", 0, 1.0).is_err());
        assert!(render(FigKind::Dot, "digraph {", 0, 1.0).is_err());
    }
}

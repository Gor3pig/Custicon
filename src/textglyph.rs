use cairo::{Context, Format, ImageSurface, PathSegment};
use pango::FontDescription;

use crate::error::{CusticonError, Result};
use crate::numfmt::{format_g, py_strip};

pub const MAX_CHARACTERS: usize = 3;

const FONT: &str = "Sans Bold 64";
const PRECISION: usize = 6;

fn number(value: f64) -> String {
    let rounded = format!("{value:.2}").parse().unwrap_or(value);
    format_g(rounded, PRECISION)
}

fn command(name: char, points: &[(f64, f64)]) -> String {
    let values: Vec<String> = points
        .iter()
        .flat_map(|(x, y)| [number(*x), number(*y)])
        .collect();
    format!("{name}{}", values.join(" "))
}

fn path_data(path: &cairo::Path) -> String {
    path.iter()
        .map(|segment| match segment {
            PathSegment::MoveTo(point) => command('M', &[point]),
            PathSegment::LineTo(point) => command('L', &[point]),
            PathSegment::CurveTo(first, second, end) => command('C', &[first, second, end]),
            PathSegment::ClosePath => "Z".to_owned(),
        })
        .collect()
}

pub fn text_to_svg(text: &str) -> Result<String> {
    let text = py_strip(text);
    if text.is_empty() {
        return Err(CusticonError::invalid_icon("the text is empty"));
    }
    if text.chars().count() > MAX_CHARACTERS {
        return Err(CusticonError::invalid_icon(format!(
            "use at most {MAX_CHARACTERS} characters"
        )));
    }
    let surface = ImageSurface::create(Format::A8, 1, 1).map_err(CusticonError::invalid_icon)?;
    let context = Context::new(&surface).map_err(CusticonError::invalid_icon)?;
    let layout = pangocairo::functions::create_layout(&context);
    layout.set_font_description(Some(&FontDescription::from_string(FONT)));
    layout.set_text(text);
    if layout.unknown_glyphs_count() > 0 {
        return Err(CusticonError::invalid_icon(
            "the font has no shape for these characters",
        ));
    }
    pangocairo::functions::layout_path(&context, &layout);
    let (left, top, right, bottom) = context
        .path_extents()
        .map_err(CusticonError::invalid_icon)?;
    if right <= left || bottom <= top {
        return Err(CusticonError::invalid_icon(
            "these characters have no visible shape",
        ));
    }
    let shape = path_data(&context.copy_path().map_err(CusticonError::invalid_icon)?);
    let [x, y] = [left, top].map(number);
    let [width, height] = [right - left, bottom - top].map(number);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {width} {height}\" width=\"{width}\" height=\"{height}\"><path d=\"{shape}\"/></svg>"
    ))
}

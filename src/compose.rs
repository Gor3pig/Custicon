use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

use crate::color::{hls_to_rgb, is_hex_color, parse_hex, rgb_to_hls, rounded_byte};
use crate::css::{
    is_no_paint, recolor_style, retint_hex_colors, reveal_escapes, strip_css, strip_external_urls,
};
use crate::error::{CusticonError, Result};
use crate::input::{check_svg_bytes, is_png, png_size, read_icon_bytes};
use crate::layout::{
    FACE_X, FACE_Y, GLYPH_SIZE, MAX_COORDINATE, MAX_STYLE_OFFSET, MAX_STYLE_SIZE, MIN_DIMENSION,
    OUTPUT_SIZE,
};
use crate::numfmt::{format_g10, parse_py_float, py_split_whitespace, py_strip, python_repr};
use crate::xmltree::{Element, Name, XML_NS, parse, serialize};

const XML_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const FORBIDDEN_TAGS: [&str; 2] = ["script", "foreignObject"];
const SAFE_REFERENCES: [&str; 2] = ["#", "data:image/"];
const REFERENCE_ATTRIBUTES: [&str; 2] = ["href", "src"];
const MASKING_TAGS: [&str; 2] = ["mask", "clipPath"];
const PAINT_PROPERTIES: [&str; 2] = ["fill", "stroke"];
const BOX_ATTRIBUTES: [&str; 3] = ["width", "height", "viewBox"];
const FLAT_TINT_ATTRIBUTES: [&str; 5] = ["fill", "stroke", "stop-color", "flood-color", "color"];
const TINT_FILTER_ID: &str = "custicon-tint";
const FOLDER_TINT_FILTER_ID: &str = "custicon-folder-tint";
const KDE_COLOR_SCHEME_ID: &str = "current-color-scheme";
const PNG_HREF: &str = "data:image/png;base64,";

pub const BADGE_CORNERS: [&str; 4] = ["tl", "tr", "bl", "br"];
pub const BADGE_MIN_SIZE: f64 = 0.15;
pub const BADGE_MAX_SIZE: f64 = 0.5;
pub const BADGE_DEFAULT_SIZE: f64 = 0.3;
pub const BADGE_DEFAULT_COLOR: &str = "#e62d42";
const BADGE_GLYPH_RATIO: f64 = 0.58;
const BADGE_MARGIN: f64 = 0.03;
const BADGE_TOP_MARGIN: f64 = 0.12;
const BADGE_LIGHT_GLYPH: &str = "#ffffff";
const BADGE_DARK_GLYPH: &str = "#241f31";
const BADGE_DARK_LUMINANCE: f64 = 0.62;

type Box4 = (f64, f64, f64, f64);

#[derive(Debug, Clone, PartialEq)]
pub enum GlyphSource {
    Path(PathBuf),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Badge {
    pub glyph: GlyphSource,
    pub color: String,
    pub corner: String,
    pub size: f64,
}

impl Badge {
    pub fn new(glyph: GlyphSource) -> Self {
        Self {
            glyph,
            color: BADGE_DEFAULT_COLOR.to_owned(),
            corner: "br".to_owned(),
            size: BADGE_DEFAULT_SIZE,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlyphStyle {
    pub color: String,
    pub size: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub tint: bool,
    pub folder_tint: Option<String>,
    pub flat_tint: bool,
    pub badge: Option<Badge>,
}

impl GlyphStyle {
    pub fn new(color: &str) -> Self {
        Self {
            color: color.to_owned(),
            size: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            tint: true,
            folder_tint: None,
            flat_tint: false,
            badge: None,
        }
    }
}

pub fn number(value: f64) -> String {
    format_g10(value)
}

fn parse_svg(data: &[u8]) -> Result<Element> {
    check_svg_bytes(data)?;
    let root = parse(data)?;
    if root.name != Name::svg("svg") {
        return Err(CusticonError::invalid_icon("not an SVG document"));
    }
    Ok(root)
}

fn unit_factor(unit: &str) -> Option<f64> {
    match unit.to_ascii_lowercase().as_str() {
        "" | "px" => Some(1.0),
        "pt" => Some(4.0 / 3.0),
        "pc" => Some(16.0),
        "mm" => Some(96.0 / 25.4),
        "cm" => Some(96.0 / 2.54),
        "in" => Some(96.0),
        _ => None,
    }
}

fn length_prefix(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        index += 1;
    }
    let digits_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    let integer_digits = index - digits_start;
    if integer_digits > 0 {
        if bytes.get(index) == Some(&b'.') {
            index += 1;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
        }
    } else if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == fraction_start {
            return None;
        }
    } else {
        return None;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut probe = index + 1;
        if matches!(bytes.get(probe), Some(b'+' | b'-')) {
            probe += 1;
        }
        let exponent_start = probe;
        while bytes.get(probe).is_some_and(u8::is_ascii_digit) {
            probe += 1;
        }
        if probe > exponent_start {
            index = probe;
        }
    }
    Some(index)
}

pub fn parse_length(value: Option<&str>) -> Option<f64> {
    let text = value
        .unwrap_or_default()
        .trim_start_matches(crate::numfmt::is_py_space);
    let end = length_prefix(text)?;
    let number_text = &text[..end];
    let rest = text[end..].trim_start_matches(crate::numfmt::is_py_space);
    let unit_end = rest
        .find(|character: char| !(character.is_ascii_alphabetic() || character == '%'))
        .unwrap_or(rest.len());
    let unit = &rest[..unit_end];
    let tail = &rest[unit_end..];
    if !py_strip(tail).is_empty() {
        return None;
    }
    let factor = unit_factor(unit)?;
    Some(number_text.parse::<f64>().ok()? * factor)
}

fn box_of(root: &Element) -> Result<Box4> {
    let (x, y, width, height) = match root.get_plain("viewBox").filter(|value| !value.is_empty()) {
        Some(view_box) => {
            let replaced = view_box.replace(',', " ");
            let parts: Vec<&str> = py_split_whitespace(&replaced).collect();
            if parts.len() != 4 {
                return Err(CusticonError::invalid_icon("invalid viewBox"));
            }
            let mut values = [0.0_f64; 4];
            for (slot, part) in values.iter_mut().zip(&parts) {
                *slot = parse_py_float(part)
                    .ok_or_else(|| CusticonError::invalid_icon("invalid viewBox"))?;
            }
            (values[0], values[1], Some(values[2]), Some(values[3]))
        }
        None => (
            0.0,
            0.0,
            parse_length(root.get_plain("width")),
            parse_length(root.get_plain("height")),
        ),
    };
    let (Some(width), Some(height)) = (width, height) else {
        return Err(CusticonError::invalid_icon("the icon has no usable size"));
    };
    if ![x, y, width, height].iter().all(|value| value.is_finite()) {
        return Err(CusticonError::invalid_icon("the icon size is not finite"));
    }
    if x.abs() > MAX_COORDINATE || y.abs() > MAX_COORDINATE {
        return Err(CusticonError::invalid_icon(
            "the icon origin is out of range",
        ));
    }
    let usable = |value: f64| (MIN_DIMENSION..=MAX_COORDINATE).contains(&value);
    if !usable(width) || !usable(height) {
        return Err(CusticonError::invalid_icon("the icon has no usable size"));
    }
    Ok((x, y, width, height))
}

fn image_element(data: &[u8], mime: &str, width: f64, height: f64, x: f64, y: f64) -> Element {
    let encoded = STANDARD.encode(data);
    let mut element = Element::new(Name::svg("image"));
    element.set_plain("width", number(width));
    element.set_plain("height", number(height));
    element.set(Name::xlink("href"), format!("data:{mime};base64,{encoded}"));
    if x != 0.0 || y != 0.0 {
        element.set_plain("x", number(x));
        element.set_plain("y", number(y));
    }
    element
}

fn raster_root(data: &[u8]) -> Result<Element> {
    let (width, height) = png_size(data)?;
    let mut root = Element::svg(
        "svg",
        &[
            ("width", &width.to_string()),
            ("height", &height.to_string()),
            ("viewBox", &format!("0 0 {width} {height}")),
        ],
    );
    root.children.push(image_element(
        data,
        "image/png",
        f64::from(width),
        f64::from(height),
        0.0,
        0.0,
    ));
    Ok(root)
}

fn is_forbidden(element: &Element) -> bool {
    let name = element.name.local.as_str();
    let is_animation = name == "set" || name.starts_with("animate");
    let targets_reference = || {
        element
            .get_plain("attributeName")
            .is_some_and(|target| target.trim().ends_with("href"))
    };
    FORBIDDEN_TAGS.contains(&name) || (is_animation && targets_reference())
}

fn sanitize(root: &mut Element) {
    root.remove_descendants_where(&is_forbidden);
    let xml_base = Name::in_namespace(XML_NS, "base");
    root.walk_mut(&mut |element| {
        let mut kept: Vec<(Name, String)> = Vec::with_capacity(element.attributes.len());
        for (key, value) in std::mem::take(&mut element.attributes) {
            let unsafe_reference = REFERENCE_ATTRIBUTES.contains(&key.local.as_str())
                && !SAFE_REFERENCES
                    .iter()
                    .any(|prefix| value.starts_with(prefix));
            let is_handler = key.namespace.is_none() && key.local.starts_with("on");
            if key == xml_base || unsafe_reference || is_handler {
                continue;
            }
            let revealed = reveal_escapes(&value);
            if revealed.to_lowercase().contains("url(") {
                kept.push((key, strip_external_urls(&revealed)));
            } else {
                kept.push((key, value));
            }
        }
        element.attributes = kept;
        if element.name.local == "style" {
            for child in element.children.drain(..) {
                element.text.push_str(&child.tail);
            }
            element.text = strip_css(&element.text);
        }
    });
}

fn recolor_node(element: &mut Element, color: &str, protected_ancestor: bool) {
    let protected = protected_ancestor || MASKING_TAGS.contains(&element.name.local.as_str());
    if !protected {
        for name in PAINT_PROPERTIES {
            if element
                .get_plain(name)
                .is_some_and(|value| !is_no_paint(value))
            {
                element.set_plain(name, color.to_owned());
            }
        }
        if let Some(style) = element.get_plain("style").map(str::to_owned) {
            element.set_plain("style", recolor_style(&style, color));
        }
    }
    for child in &mut element.children {
        recolor_node(child, color, protected);
    }
}

fn recolor(root: &mut Element, color: &str) {
    root.remove_descendants_where(&|element| element.name.local == "style");
    recolor_node(root, color, false);
}

fn unique_id(wanted: &str, taken: &HashSet<String>) -> String {
    let mut candidate = wanted.to_owned();
    let mut counter = 1;
    while taken.contains(&candidate) {
        counter += 1;
        candidate = format!("{wanted}-{counter}");
    }
    candidate
}

fn filter_element(filter_id: &str) -> Element {
    Element::svg(
        "filter",
        &[
            ("id", filter_id),
            ("x", "0"),
            ("y", "0"),
            ("width", "100%"),
            ("height", "100%"),
            ("color-interpolation-filters", "sRGB"),
        ],
    )
}

fn tint_filter(color: &str, filter_id: &str) -> Element {
    let mut filter = filter_element(filter_id);
    filter
        .children
        .push(Element::svg("feFlood", &[("flood-color", color)]));
    filter.children.push(Element::svg(
        "feComposite",
        &[("in2", "SourceAlpha"), ("operator", "in")],
    ));
    let mut defs = Element::svg("defs", &[]);
    defs.children.push(filter);
    defs
}

fn folder_tint_filter(color: &str, filter_id: &str) -> Element {
    let mut filter = filter_element(filter_id);
    filter.children.push(Element::svg(
        "feFlood",
        &[("flood-color", color), ("result", "tint")],
    ));
    filter.children.push(Element::svg(
        "feBlend",
        &[
            ("in", "tint"),
            ("in2", "SourceGraphic"),
            ("mode", "color"),
            ("result", "blended"),
        ],
    ));
    filter.children.push(Element::svg(
        "feComposite",
        &[
            ("in", "blended"),
            ("in2", "SourceAlpha"),
            ("operator", "in"),
        ],
    ));
    let mut defs = Element::svg("defs", &[]);
    defs.children.push(filter);
    defs
}

fn tint_folder(folder: &mut Element, color: &str, taken_ids: &HashSet<String>) {
    let filter_id = unique_id(FOLDER_TINT_FILTER_ID, taken_ids);
    let mut group = Element::svg("g", &[("filter", &format!("url(#{filter_id})"))]);
    group.children = std::mem::take(&mut folder.children);
    folder.children.push(folder_tint_filter(color, &filter_id));
    folder.children.push(group);
}

fn hue_of(color: &str) -> Option<(f64, f64)> {
    let (red, green, blue) = parse_hex(color)?;
    let (hue, _lightness, saturation) = rgb_to_hls(red, green, blue);
    Some((hue, saturation))
}

fn strict_base64() -> GeneralPurpose {
    GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireCanonical)
            .with_decode_allow_trailing_bits(true),
    )
}

fn retint_png(data: &[u8], hue: f64, saturation: f64) -> Option<Vec<u8>> {
    png_size(data).ok()?;
    let mut source = cairo::ImageSurface::create_from_png(&mut Cursor::new(data)).ok()?;
    let (width, height, stride) = (source.width(), source.height(), source.stride());
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    {
        let pixels = source.data().ok()?;
        let mut result = surface.data().ok()?;
        let mut cache: HashMap<[u8; 4], [u8; 4]> = HashMap::new();
        let row_bytes = usize::try_from(width).ok()? * 4;
        for row in 0..usize::try_from(height).ok()? {
            let base = row * usize::try_from(stride).ok()?;
            for offset in (base..base + row_bytes).step_by(4) {
                let pixel: [u8; 4] = pixels.get(offset..offset + 4)?.try_into().ok()?;
                let alpha = pixel[3];
                if alpha == 0 {
                    continue;
                }
                let converted = *cache.entry(pixel).or_insert_with(|| {
                    let unpremultiply = |value: u8| {
                        (f64::from(value) * 255.0 / f64::from(alpha))
                            .round_ties_even()
                            .min(255.0)
                            / 255.0
                    };
                    let (blue, green, red) = (
                        unpremultiply(pixel[0]),
                        unpremultiply(pixel[1]),
                        unpremultiply(pixel[2]),
                    );
                    let (_hue, lightness, _saturation) = rgb_to_hls(red, green, blue);
                    let (new_red, new_green, new_blue) = hls_to_rgb(hue, lightness, saturation);
                    let premultiply = |channel: f64| rounded_byte(channel * f64::from(alpha));
                    [
                        premultiply(new_blue),
                        premultiply(new_green),
                        premultiply(new_red),
                        alpha,
                    ]
                });
                result
                    .get_mut(offset..offset + 4)?
                    .copy_from_slice(&converted);
            }
        }
    }
    let mut output = Vec::new();
    surface.write_to_png(&mut output).ok()?;
    Some(output)
}

fn retint_image(element: &mut Element, hue: f64, saturation: f64) -> bool {
    let key = Name::xlink("href");
    let href = element
        .get(&key)
        .filter(|value| !value.is_empty())
        .or_else(|| element.get_plain("href"))
        .unwrap_or_default()
        .to_owned();
    let Some(encoded) = href.strip_prefix(PNG_HREF) else {
        return false;
    };
    let Ok(decoded) = strict_base64().decode(encoded) else {
        return false;
    };
    let Some(data) = retint_png(&decoded, hue, saturation) else {
        return false;
    };
    element.remove_attribute(&Name::plain("href"));
    element.set(key, format!("{PNG_HREF}{}", STANDARD.encode(data)));
    true
}

fn flat_tint_folder(folder: &mut Element, color: &str) -> bool {
    let mut has_filter = false;
    folder.walk(&mut |element| has_filter |= element.name.local == "filter");
    if has_filter {
        return false;
    }
    let Some((hue, saturation)) = hue_of(color) else {
        return false;
    };
    if !retint_images(folder, hue, saturation) {
        return false;
    }
    let mut changed = images_present(folder);
    let mut convert = |value: &str| -> String {
        let result = retint_hex_colors(value, hue, saturation);
        changed = changed || result != value;
        result
    };
    folder.walk_mut(&mut |element| {
        for name in FLAT_TINT_ATTRIBUTES {
            if let Some(value) = element.get_plain(name).map(str::to_owned) {
                element.set_plain(name, convert(&value));
            }
        }
        if let Some(style) = element.get_plain("style").map(str::to_owned) {
            element.set_plain("style", convert(&style));
        }
        if element.name.local == "style" {
            if !element.text.is_empty() {
                element.text = convert(&element.text);
            }
            if element.get_plain("id") == Some(KDE_COLOR_SCHEME_ID) {
                element.remove_attribute(&Name::plain("id"));
            }
        }
    });
    changed
}

fn retint_images(element: &mut Element, hue: f64, saturation: f64) -> bool {
    if element.name.local == "image" && !retint_image(element, hue, saturation) {
        return false;
    }
    element
        .children
        .iter_mut()
        .all(|child| retint_images(child, hue, saturation))
}

fn images_present(root: &Element) -> bool {
    let mut present = false;
    root.walk(&mut |element| present |= element.name.local == "image");
    present
}

fn taken_ids_of(root: &Element) -> HashSet<String> {
    let mut ids = HashSet::new();
    root.walk(&mut |element| {
        if let Some(id) = element.get_plain("id").filter(|id| !id.is_empty()) {
            ids.insert(id.to_owned());
        }
    });
    ids
}

fn load_folder(path: &std::path::Path) -> Result<Element> {
    let data = read_icon_bytes(path)?;
    let mut root = if is_png(&data) {
        raster_root(&data)?
    } else {
        parse_svg(&data)?
    };
    sanitize(&mut root);
    Ok(root)
}

pub fn tinted_folder_svg(
    folder_file: &std::path::Path,
    color: &str,
    flat: bool,
) -> Result<Vec<u8>> {
    if !is_hex_color(color) {
        return Err(CusticonError::invalid_icon(format!(
            "invalid color {}",
            python_repr(color)
        )));
    }
    let mut folder = load_folder(folder_file)?;
    if !(flat && flat_tint_folder(&mut folder, color)) {
        let taken = taken_ids_of(&folder);
        tint_folder(&mut folder, color, &taken);
    }
    Ok(format!("{XML_HEADER}{}", serialize(&folder)).into_bytes())
}

pub fn colored_svg(data: &[u8], color: &str) -> Result<Vec<u8>> {
    let mut root = parse_svg(data)?;
    sanitize(&mut root);
    recolor(&mut root, color);
    if root.get_plain("fill").is_none() {
        root.set_plain("fill", color.to_owned());
    }
    Ok(serialize(&root).into_bytes())
}

pub fn check_glyph(data: &[u8]) -> Result<()> {
    let source = GlyphSource::Bytes(data.to_vec());
    load_glyph(&source, &GlyphStyle::new("#ffffff"), &HashSet::new()).map(|_| ())
}

fn load_glyph(
    source: &GlyphSource,
    style: &GlyphStyle,
    taken_ids: &HashSet<String>,
) -> Result<(Vec<Element>, Box4)> {
    let data = match source {
        GlyphSource::Bytes(bytes) => bytes.clone(),
        GlyphSource::Path(path) => read_icon_bytes(path)?,
    };
    if is_png(&data) {
        let (width, height) = png_size(&data)?;
        let mut image = image_element(
            &data,
            "image/png",
            f64::from(width),
            f64::from(height),
            0.0,
            0.0,
        );
        let mut elements = Vec::new();
        if style.tint {
            let filter_id = unique_id(TINT_FILTER_ID, taken_ids);
            image.set_plain("filter", format!("url(#{filter_id})"));
            elements.push(tint_filter(&style.color, &filter_id));
        }
        elements.push(image);
        return Ok((elements, (0.0, 0.0, f64::from(width), f64::from(height))));
    }
    let mut root = parse_svg(&data)?;
    sanitize(&mut root);
    if style.tint {
        recolor(&mut root, &style.color);
        root.set_plain("fill", style.color.clone());
    }
    let (x, y, width, height) = box_of(&root)?;
    let document = format!("{XML_HEADER}{}", serialize(&root)).into_bytes();
    Ok((
        vec![image_element(
            &document,
            "image/svg+xml",
            width,
            height,
            x,
            y,
        )],
        (x, y, width, height),
    ))
}

fn badge_glyph_color(disc: &str) -> &'static str {
    let (red, green, blue) = parse_hex(disc).unwrap_or((0.0, 0.0, 0.0));
    let luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    if luminance > BADGE_DARK_LUMINANCE {
        BADGE_DARK_GLYPH
    } else {
        BADGE_LIGHT_GLYPH
    }
}

fn check_badge(badge: &Badge) -> Result<()> {
    if !is_hex_color(&badge.color) {
        return Err(CusticonError::invalid_icon(format!(
            "invalid badge color {}",
            python_repr(&badge.color)
        )));
    }
    if !BADGE_CORNERS.contains(&badge.corner.as_str()) {
        return Err(CusticonError::invalid_icon(format!(
            "invalid badge corner {}",
            python_repr(&badge.corner)
        )));
    }
    if !badge.size.is_finite() {
        return Err(CusticonError::invalid_icon("invalid badge size"));
    }
    if !(BADGE_MIN_SIZE..=BADGE_MAX_SIZE).contains(&badge.size) {
        return Err(CusticonError::invalid_icon(format!(
            "badge size must be between {} and {}",
            python_float_text(BADGE_MIN_SIZE),
            python_float_text(BADGE_MAX_SIZE)
        )));
    }
    Ok(())
}

pub(crate) fn python_float_text(value: f64) -> String {
    let text = format!("{value}");
    if text.contains('.') {
        text
    } else {
        format!("{text}.0")
    }
}

fn translation(center_x: f64, center_y: f64, scale: f64, glyph_box: Box4) -> String {
    let (glyph_x, glyph_y, glyph_width, glyph_height) = glyph_box;
    format!(
        "translate({} {}) scale({}) translate({} {})",
        number(center_x),
        number(center_y),
        number(scale),
        number(-(glyph_x + glyph_width / 2.0)),
        number(-(glyph_y + glyph_height / 2.0))
    )
}

fn add_badge(
    result: &mut Element,
    badge: &Badge,
    folder_box: Box4,
    taken_ids: &HashSet<String>,
) -> Result<()> {
    let (folder_x, folder_y, folder_width, folder_height) = folder_box;
    let diameter = badge.size * folder_width;
    let margin = BADGE_MARGIN * folder_width;
    let center_x = if badge.corner.ends_with('l') {
        folder_x + margin + diameter / 2.0
    } else {
        folder_x + folder_width - margin - diameter / 2.0
    };
    let center_y = if badge.corner.starts_with('t') {
        folder_y + BADGE_TOP_MARGIN * folder_height + diameter / 2.0
    } else {
        folder_y + folder_height - margin - diameter / 2.0
    };
    result.children.push(Element::svg(
        "circle",
        &[
            ("cx", &number(center_x)),
            ("cy", &number(center_y)),
            ("r", &number(diameter / 2.0)),
            ("fill", &badge.color),
            ("stroke", "#ffffff"),
            ("stroke-opacity", "0.9"),
            ("stroke-width", &number(diameter * 0.045)),
        ],
    ));
    let glyph_style = GlyphStyle::new(badge_glyph_color(&badge.color));
    let (elements, glyph_box) = load_glyph(&badge.glyph, &glyph_style, taken_ids)?;
    let scale = BADGE_GLYPH_RATIO * diameter / glyph_box.2.max(glyph_box.3);
    let mut group = Element::svg(
        "g",
        &[(
            "transform",
            &translation(center_x, center_y, scale, glyph_box),
        )],
    );
    group.children = elements;
    result.children.push(group);
    Ok(())
}

fn check_style(style: &GlyphStyle) -> Result<()> {
    if let Some(badge) = &style.badge {
        check_badge(badge)?;
    }
    if !is_hex_color(&style.color) {
        return Err(CusticonError::invalid_icon(format!(
            "invalid color {}",
            python_repr(&style.color)
        )));
    }
    if let Some(tint) = &style.folder_tint
        && !is_hex_color(tint)
    {
        return Err(CusticonError::invalid_icon(format!(
            "invalid folder tint {}",
            python_repr(tint)
        )));
    }
    for (value, limit) in [
        (style.size, MAX_STYLE_SIZE),
        (style.offset_x, MAX_STYLE_OFFSET),
        (style.offset_y, MAX_STYLE_OFFSET),
    ] {
        if !value.is_finite() || value.abs() > limit {
            return Err(CusticonError::invalid_icon(
                "the pictogram size or position is out of range",
            ));
        }
    }
    if style.size <= 0.0 {
        return Err(CusticonError::invalid_icon(
            "the pictogram size must be positive",
        ));
    }
    Ok(())
}

pub fn compose(
    folder_file: &std::path::Path,
    glyph: Option<&GlyphSource>,
    style: &GlyphStyle,
) -> Result<String> {
    check_style(style)?;
    if glyph.is_none() && style.badge.is_none() {
        return Err(CusticonError::invalid_icon(
            "nothing to draw: choose a pictogram or a badge",
        ));
    }
    let mut folder = load_folder(folder_file)?;
    let taken_ids = taken_ids_of(&folder);
    if let Some(tint) = &style.folder_tint
        && !(style.flat_tint && flat_tint_folder(&mut folder, tint))
    {
        tint_folder(&mut folder, tint, &taken_ids);
    }
    let folder_box = box_of(&folder)?;
    let (folder_x, folder_y, folder_width, folder_height) = folder_box;

    let mut result = Element::svg(
        "svg",
        &[
            ("width", &OUTPUT_SIZE.to_string()),
            ("height", &OUTPUT_SIZE.to_string()),
            (
                "viewBox",
                &[folder_x, folder_y, folder_width, folder_height]
                    .map(number)
                    .join(" "),
            ),
        ],
    );
    for (key, value) in &folder.attributes {
        let is_box = key.namespace.is_none() && BOX_ATTRIBUTES.contains(&key.local.as_str());
        if !is_box {
            result.set(key.clone(), value.clone());
        }
    }
    result.children = std::mem::take(&mut folder.children);

    if let Some(source) = glyph {
        let (elements, glyph_box) = load_glyph(source, style, &taken_ids)?;
        let scale = GLYPH_SIZE * style.size * folder_width / glyph_box.2.max(glyph_box.3);
        let center_x = folder_x + (FACE_X + style.offset_x) * folder_width;
        let center_y = folder_y + (FACE_Y + style.offset_y) * folder_height;
        let mut group = Element::svg(
            "g",
            &[(
                "transform",
                &translation(center_x, center_y, scale, glyph_box),
            )],
        );
        group.children = elements;
        result.children.push(group);
    }
    if let Some(badge) = &style.badge {
        add_badge(&mut result, badge, folder_box, &taken_ids)?;
    }
    Ok(format!("{XML_HEADER}{}\n", serialize(&result)))
}

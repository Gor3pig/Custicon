use std::path::PathBuf;

use custicon::compose::{Badge, GlyphSource, GlyphStyle, compose, tinted_folder_svg};
use custicon::css::{recolor_style, retint_hex_colors, strip_css};
use custicon::error::CusticonError;
use custicon::numfmt::format_g10;
use custicon::render::{auto_glyph_color, raster_from_bytes, raster_from_svg};
use custicon::xmltree::{parse, serialize};
use proptest::prelude::*;

const HEAD: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 16 16\"";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

struct TemporaryIcon(PathBuf);

impl TemporaryIcon {
    fn new(data: &[u8]) -> std::io::Result<Self> {
        let thread = format!("{:?}", std::thread::current().id());
        let digits: String = thread.chars().filter(char::is_ascii_digit).collect();
        let path = std::env::temp_dir().join(format!(
            "custicon-property-{}-{digits}.svg",
            std::process::id()
        ));
        std::fs::write(&path, data)?;
        Ok(Self(path))
    }
}

impl Drop for TemporaryIcon {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn attribute() -> impl Strategy<Value = String> {
    let name = prop::sample::select(vec![
        "fill",
        "stroke",
        "style",
        "id",
        "x",
        "width",
        "height",
        "xlink:href",
        "href",
        "filter",
        "transform",
        "d",
        "opacity",
        "class",
        "stop-color",
    ]);
    let value = prop_oneof![
        prop::sample::select(vec![
            "#abc",
            "#12ab34",
            "none",
            "url(#a)",
            "url( 'http://x/y' )",
            "5mm",
            "nan",
            "1e9",
            "-3",
            "fill:red;stroke:#fff",
            "data:image/png;base64,AAAA",
            "#a",
            "file:///etc/passwd",
            "M0 0h9v9z",
            "rotate(30)",
            "custicon-folder-tint",
        ])
        .prop_map(str::to_owned),
        "[ a-z0-9#:;().%éü-]{0,12}",
    ];
    (name, value).prop_map(|(name, value)| format!(" {name}=\"{value}\""))
}

fn element() -> impl Strategy<Value = String> {
    let tag = prop::sample::select(vec![
        "g",
        "rect",
        "path",
        "style",
        "mask",
        "clipPath",
        "defs",
        "use",
        "image",
        "filter",
        "text",
        "script",
        "foreignObject",
        "linearGradient",
        "stop",
        "feFlood",
    ]);
    let unique = |attributes: Vec<String>| {
        let mut names = std::collections::HashSet::new();
        attributes
            .into_iter()
            .filter(|a| names.insert(a.split('=').next().unwrap_or_default().to_owned()))
            .collect::<String>()
    };
    let attributes = prop::collection::vec(attribute(), 0..4)
        .prop_map(unique)
        .boxed();
    let leaf = (tag.clone(), attributes.clone(), "[ a-z#@;:(){}é]{0,12}")
        .prop_map(|(tag, attributes, text)| format!("<{tag}{attributes}>{text}</{tag}>"));
    leaf.prop_recursive(4, 24, 4, move |inner| {
        (
            tag.clone(),
            attributes.clone(),
            prop::collection::vec(inner, 0..4),
        )
            .prop_map(|(tag, attributes, children)| {
                format!("<{tag}{attributes}>{}</{tag}>", children.concat())
            })
    })
}

fn document() -> impl Strategy<Value = String> {
    prop::collection::vec(element(), 0..5)
        .prop_map(|children| format!("{HEAD}>{}</svg>", children.concat()))
}

fn style() -> impl Strategy<Value = GlyphStyle> {
    (
        "#[0-9a-f]{6}",
        0.05..3.0_f64,
        -0.5..0.5_f64,
        any::<bool>(),
        prop::option::of("#[0-9a-f]{6}"),
        any::<bool>(),
    )
        .prop_map(
            |(color, size, offset, tint, folder_tint, flat_tint)| GlyphStyle {
                size,
                offset_x: offset,
                offset_y: -offset,
                tint,
                folder_tint,
                flat_tint,
                ..GlyphStyle::new(&color)
            },
        )
}

fn is_icon_error<T>(result: &Result<T, CusticonError>) -> bool {
    matches!(result, Ok(_) | Err(CusticonError::InvalidIcon(_)))
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn arbitrary_bytes_never_crash(data in prop::collection::vec(any::<u8>(), 0..400), png in any::<bool>()) {
        let data = if png { [PNG_MAGIC, &data].concat() } else { data };
        prop_assert!(is_icon_error(&raster_from_bytes(&data, 16)));
        prop_assert!(is_icon_error(&auto_glyph_color(&data, "x")));
        let folder = TemporaryIcon::new(&data)?;
        let glyph = GlyphSource::Bytes(data);
        prop_assert!(is_icon_error(&compose(&folder.0, Some(&glyph), &GlyphStyle::new("#112233"))));
        prop_assert!(is_icon_error(&tinted_folder_svg(&folder.0, "#112233", true)));
    }

    #[test]
    fn a_composed_icon_can_always_be_drawn_and_holds_nothing_active(
        folder in document(), glyph in document(), mut style in style(), badge in any::<bool>()
    ) {
        let source = GlyphSource::Bytes(glyph.into_bytes());
        if badge {
            style.badge = Some(Badge::new(source.clone()));
        }
        let folder = TemporaryIcon::new(folder.as_bytes())?;
        let first = compose(&folder.0, Some(&source), &style);
        prop_assert!(first.is_ok(), "{first:?}");
        let svg = first.unwrap_or_default();
        prop_assert_eq!(compose(&folder.0, Some(&source), &style), Ok(svg.clone()));
        let drawn = raster_from_svg(svg.as_bytes(), 32);
        prop_assert!(drawn.is_ok(), "{drawn:?}");
        for forbidden in ["<script", "<foreignObject", "href=\"file:", "http://x/y", "NaN", "inf "] {
            prop_assert!(!svg.contains(forbidden), "{forbidden} in {svg}");
        }
    }

    #[test]
    fn serializing_is_stable_once_parsed(text in document()) {
        let tree = parse(text.as_bytes());
        prop_assert!(tree.is_ok());
        if let Ok(tree) = tree {
            prop_assert_eq!(parse(serialize(&tree).as_bytes()), Ok(tree));
        }
    }

    #[test]
    fn text_scanners_accept_any_text(text in "\\PC{0,60}", glue in "(url\\(|@import|#abc|'|\"|;|\\)| |é){0,12}") {
        let text = format!("{glue}{text}{glue}");
        let stripped = strip_css(&text);
        prop_assert!(!stripped.to_ascii_lowercase().contains("url(http"));
        recolor_style(&text, "#123456");
        retint_hex_colors(&text, 0.3, 0.6);
    }

    #[test]
    fn printed_numbers_keep_ten_digits(value in -1e9..1e9_f64) {
        let read: f64 = format_g10(value).parse().map_err(|_| TestCaseError::fail("not a number"))?;
        prop_assert!((read - value).abs() <= value.abs() * 1e-9);
    }
}

mod support;

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cairo::{Context, Format, ImageSurface};
use custicon::color::{is_hex_color, parse_hex};
use custicon::compose::{
    BADGE_CORNERS, BADGE_DEFAULT_COLOR, Badge, GlyphSource, GlyphStyle, colored_svg, compose,
    tinted_folder_svg,
};
use custicon::error::CusticonError;
use custicon::layout::{
    FACE_X, FACE_Y, GLYPH_SIZE, MAX_IMAGE_SIDE, MAX_STYLE_OFFSET, MAX_STYLE_SIZE, MAX_SVG_DEPTH,
    MAX_SVG_TAGS,
};
use custicon::render::{auto_glyph_color, raster_from_png, raster_from_svg};
use roxmltree::{Document, Node};
use support::{Scratch, TestResult};

type Failure = Box<dyn Error>;
type Icon = Result<String, CusticonError>;

const OPEN: &str =
    "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
const RED: &str = "#e01b24";
const GREEN: &str = "#00ff00";
const DARK: &str = "#112233";
const XLINK: &str = "http://www.w3.org/1999/xlink";

fn plain_folder(color: &str) -> String {
    format!(
        "{OPEN} width=\"128\" height=\"128\" viewBox=\"0 0 128 128\"><rect x=\"8\" y=\"16\" width=\"112\" height=\"100\" fill=\"{color}\"/></svg>"
    )
}

fn full_folder(attributes: &str, before: &str) -> String {
    format!(
        "{OPEN} viewBox=\"0 0 128 128\">{before}<rect width=\"128\" height=\"128\" {attributes}/></svg>"
    )
}

fn plain_glyph() -> String {
    glyph("<path d=\"M0 0h16v16H0z\" fill=\"#2e3436\"/>")
}

fn glyph(body: &str) -> String {
    format!("{OPEN} width=\"16\" height=\"16\" viewBox=\"0 0 16 16\">{body}</svg>")
}

fn image(width: i32, height: i32, color: (f64, f64, f64, f64)) -> Result<Vec<u8>, Failure> {
    let surface = ImageSurface::create(Format::ARgb32, width, height)?;
    let context = Context::new(&surface)?;
    context.set_source_rgba(color.0, color.1, color.2, color.3);
    context.rectangle(0.0, 0.0, f64::from(width) / 2.0, f64::from(height));
    context.fill()?;
    drop(context);
    let mut data = Vec::new();
    surface.write_to_png(&mut data)?;
    Ok(data)
}

struct Bench {
    scratch: Scratch,
    folder: PathBuf,
}

impl Bench {
    fn new(label: &str) -> Result<Self, Failure> {
        let scratch = Scratch::new(&format!("compose-{label}"))?;
        let folder = scratch.path().join("folder.svg");
        fs::write(&folder, plain_folder("#3366cc"))?;
        Ok(Self { scratch, folder })
    }

    fn icon(&self, glyph: &str, style: &GlyphStyle) -> Icon {
        self.icon_of(glyph.as_bytes(), style)
    }

    fn icon_of(&self, glyph: &[u8], style: &GlyphStyle) -> Icon {
        compose(
            &self.folder,
            Some(&GlyphSource::Bytes(glyph.to_vec())),
            style,
        )
    }

    fn on(&self, folder: &str, style: &GlyphStyle) -> Icon {
        let path = self.scratch.path().join("other.svg");
        fs::write(&path, folder).map_err(CusticonError::store)?;
        compose(
            &path,
            Some(&GlyphSource::Bytes(plain_glyph().into_bytes())),
            style,
        )
    }
}

fn tinted(color: &str) -> GlyphStyle {
    GlyphStyle {
        folder_tint: Some(color.to_owned()),
        ..GlyphStyle::new(GREEN)
    }
}

fn untouched() -> GlyphStyle {
    GlyphStyle {
        tint: false,
        ..GlyphStyle::new(DARK)
    }
}

fn look(svg: &str, x: usize, y: usize) -> Result<(f64, f64, f64, f64), Failure> {
    Ok(raster_from_svg(svg.as_bytes(), 128)?.pixel(x, y))
}

fn shows(svg: &str, x: usize, y: usize, color: &str) -> Result<bool, Failure> {
    let (red, green, blue, alpha) = look(svg, x, y)?;
    let wanted = parse_hex(color).ok_or("not a color")?;
    let near = |found: f64, wanted: f64| (found - wanted).abs() < 0.02;
    Ok(near(red, wanted.0) && near(green, wanted.1) && near(blue, wanted.2) && near(alpha, 1.0))
}

fn embedded(svg: &str) -> Result<Vec<String>, Failure> {
    let mut found = Vec::new();
    for part in svg.split("data:image/svg+xml;base64,").skip(1) {
        let data = part.split('"').next().unwrap_or_default();
        found.push(String::from_utf8(STANDARD.decode(data)?)?);
    }
    Ok(found)
}

fn inner(svg: &str) -> Result<String, Failure> {
    Ok(embedded(svg)?.into_iter().next().ok_or("no pictogram")?)
}

fn numbers(text: &str) -> Vec<f64> {
    let parts = text.split(|character: char| !matches!(character, '0'..='9' | '.' | '-' | 'e'));
    parts.filter_map(|part| part.parse().ok()).collect()
}

fn placement(svg: &str) -> Result<Vec<f64>, Failure> {
    let document = Document::parse(svg)?;
    let mut groups = document
        .descendants()
        .filter(|node| node.has_tag_name("g") || node.tag_name().name() == "g");
    let moved = groups.rfind(|node| node.attribute("transform").is_some());
    Ok(numbers(
        moved
            .and_then(|node| node.attribute("transform"))
            .ok_or("no transform")?,
    ))
}

fn identifiers(svg: &str) -> Vec<String> {
    let parts = svg.split(" id=\"").skip(1);
    parts
        .filter_map(|part| Some(part.split('"').next()?.to_owned()))
        .collect()
}

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-6
}

fn is_refused<T>(result: &Result<T, CusticonError>) -> bool {
    matches!(result, Err(CusticonError::InvalidIcon(_)))
}

#[test]
fn the_pictogram_is_drawn_on_the_face_of_the_folder() -> TestResult {
    let bench = Bench::new("face")?;
    let svg = bench.icon(&plain_glyph(), &GlyphStyle::new(GREEN))?;
    let document = Document::parse(&svg)?;
    let root = document.root_element();
    assert_eq!(root.attribute("viewBox"), Some("0 0 128 128"));
    assert_eq!(
        (root.attribute("width"), root.attribute("height")),
        (Some("128"), Some("128"))
    );
    assert!(shows(&svg, 64, 76, GREEN)?);
    assert!(shows(&svg, 20, 100, "#3366cc")?);
    assert_eq!(look(&svg, 2, 2)?.3, 0.0);
    assert!(!svg.contains("feBlend") && identifiers(&svg).is_empty());
    assert_eq!(bench.icon(&plain_glyph(), &GlyphStyle::new(GREEN))?, svg);
    Ok(())
}

#[test]
fn size_and_offsets_place_the_pictogram() -> TestResult {
    let bench = Bench::new("place")?;
    let base = placement(&bench.icon(&plain_glyph(), &GlyphStyle::new(RED))?)?;
    let style = GlyphStyle {
        size: 2.0,
        offset_x: 0.1,
        offset_y: -0.1,
        ..GlyphStyle::new(RED)
    };
    let moved = placement(&bench.icon(&plain_glyph(), &style)?)?;
    let pairs = [(0, 12.8), (1, -12.8), (2, base[2])];
    for (index, distance) in pairs {
        assert!(
            (moved[index] - base[index] - distance).abs() < 1e-3,
            "{moved:?} {base:?}"
        );
    }
    let wide = format!("{OPEN} viewBox=\"4 6 32 8\"><path d=\"M4 6h32v8H4z\"/></svg>");
    let folder = format!(
        "{OPEN} viewBox=\"10 20 256 128\"><rect x=\"10\" y=\"20\" width=\"256\" height=\"128\" fill=\"#3366cc\"/></svg>"
    );
    let path = bench.scratch.path().join("wide.svg");
    fs::write(&path, folder)?;
    let svg = compose(
        &path,
        Some(&GlyphSource::Bytes(wide.into_bytes())),
        &GlyphStyle::new(RED),
    )?;
    let found = placement(&svg)?;
    let wanted = [
        10.0 + FACE_X * 256.0,
        20.0 + FACE_Y * 128.0,
        GLYPH_SIZE * 256.0 / 32.0,
        -20.0,
        -10.0,
    ];
    assert!(
        found
            .iter()
            .zip(wanted)
            .all(|(found, wanted)| close(*found, wanted)),
        "{found:?}"
    );
    assert!(svg.contains("viewBox=\"10 20 256 128\""));
    let tall = format!("{OPEN} viewBox=\"0 0 8 32\"><path d=\"M0 0h8v32H0z\"/></svg>");
    let found = placement(&bench.icon(&tall, &GlyphStyle::new(RED))?)?;
    assert!(close(found[2], GLYPH_SIZE * 128.0 / 32.0));
    Ok(())
}

#[test]
fn boxes_come_from_the_size_when_there_is_no_view_box() -> TestResult {
    let bench = Bench::new("boxes")?;
    let sized = |size: &str| format!("{OPEN} {size}><path d=\"M0 0h9999v9999H0z\"/></svg>");
    let scale = |svg: &str| -> Result<f64, Failure> { Ok(placement(svg)?[2]) };
    let accepted = [
        ("width=\"32\" height=\"32\"", 32.0),
        ("width=\"1e3\" height=\"2.5e1\"", 1000.0),
        ("width=\"16px\" height=\"16\"", 16.0),
        ("width=\"12pt\" height=\"12pt\"", 16.0),
        ("width=\"1in\" height=\"1in\"", 96.0),
        ("viewBox=\"0,0,16,16\"", 16.0),
    ];
    for (size, side) in accepted {
        let svg = bench.icon(&sized(size), &GlyphStyle::new(GREEN))?;
        assert!(
            (scale(&svg)? - GLYPH_SIZE * 128.0 / side).abs() < 1e-3,
            "{size}"
        );
        assert!(side > 100.0 || shows(&svg, 64, 76, GREEN)?, "{size}");
    }
    let refused = [
        "viewBox=\"0 0 nan nan\"",
        "viewBox=\"0 0 inf inf\"",
        "viewBox=\"0 0 1e308 1e308\"",
        "viewBox=\"0 0 1e-320 1e-320\"",
        "viewBox=\"nan 0 16 16\"",
        "viewBox=\"1e30 0 16 16\"",
        "width=\"1e999\" height=\"16\"",
        "width=\"nan\" height=\"16\"",
        "width=\"2em\" height=\"2em\"",
        "width=\"100%\" height=\"100%\"",
        "width=\"auto\" height=\"16\"",
        "",
    ];
    for size in refused {
        assert!(
            is_refused(&bench.icon(&sized(size), &GlyphStyle::new(RED))),
            "{size}"
        );
    }
    let far = format!(
        "{OPEN} viewBox=\"123456.5 0 16 16\"><rect x=\"123456.5\" width=\"16\" height=\"16\"/></svg>"
    );
    assert!(bench.on(&far, &GlyphStyle::new(RED))?.contains("123456.5"));
    let small = format!(
        "{OPEN} width=\"64\" height=\"64\"><rect x=\"4\" y=\"8\" width=\"56\" height=\"50\"/></svg>"
    );
    let svg = bench.on(&small, &GlyphStyle::new(GREEN))?;
    assert!(svg.contains("viewBox=\"0 0 64 64\"") && shows(&svg, 64, 76, GREEN)?);
    Ok(())
}

#[test]
fn unusable_styles_and_documents_are_refused() -> TestResult {
    let bench = Bench::new("refused")?;
    let plain = || GlyphStyle::new(RED);
    let badge = |change: fn(&mut Badge)| {
        let mut badge = Badge::new(GlyphSource::Bytes(plain_glyph().into_bytes()));
        change(&mut badge);
        GlyphStyle {
            badge: Some(badge),
            ..GlyphStyle::new(RED)
        }
    };
    let styles = [
        GlyphStyle::new("red"),
        GlyphStyle::new("#aabbcc\n"),
        GlyphStyle {
            size: 0.0,
            ..plain()
        },
        GlyphStyle {
            size: -1.0,
            ..plain()
        },
        GlyphStyle {
            size: f64::NAN,
            ..plain()
        },
        GlyphStyle {
            size: MAX_STYLE_SIZE * 2.0,
            ..plain()
        },
        GlyphStyle {
            offset_x: f64::INFINITY,
            ..plain()
        },
        GlyphStyle {
            offset_x: MAX_STYLE_OFFSET * 2.0,
            ..plain()
        },
        GlyphStyle {
            offset_y: -MAX_STYLE_OFFSET * 2.0,
            ..plain()
        },
        tinted("red"),
        tinted("#12345"),
        tinted("url(#x)"),
        badge(|badge| badge.color = "red".to_owned()),
        badge(|badge| badge.corner = "middle".to_owned()),
        badge(|badge| badge.size = 0.05),
        badge(|badge| badge.size = 0.9),
        badge(|badge| badge.size = f64::NAN),
    ];
    for style in &styles {
        assert!(is_refused(&bench.icon(&plain_glyph(), style)), "{style:?}");
    }
    let nested = |depth: usize| {
        let (open, close) = ("<g>".repeat(depth), "</g>".repeat(depth));
        glyph(&format!("{open}<path d=\"M0 0h16v16H0z\"/>{close}"))
    };
    let mut entities = "<!ENTITY a \"aaaaaaaaaa\">".to_owned();
    for (previous, name) in "abcdefg".chars().zip("bcdefgh".chars()) {
        let content = format!("&{previous};").repeat(10);
        entities.push_str(&format!("<!ENTITY {name} \"{content}\">"));
    }
    let documents = [
        "this is not xml".to_owned(),
        "<html><body/></html>".to_owned(),
        glyph(&"<g/>".repeat(MAX_SVG_TAGS + 1)),
        nested(MAX_SVG_DEPTH + 1),
        nested(1200),
        nested(100_000),
        format!(
            "<?xml version=\"1.0\"?><!DOCTYPE svg [{entities}]>{}",
            glyph("<text>&h;</text>")
        ),
    ];
    for document in &documents {
        let start: String = document.chars().take(60).collect();
        assert!(is_refused(&bench.icon(document, &plain())), "{start}");
        assert!(
            is_refused(&colored_svg(document.as_bytes(), RED)),
            "{start}"
        );
    }
    for encoding in ["foo", "xyz-9", "shift_jis", "utf-7"] {
        let document = format!(
            "<?xml version=\"1.0\" encoding=\"{encoding}\"?>{}",
            plain_glyph()
        );
        assert!(is_refused(&bench.icon(&document, &plain())), "{encoding}");
    }
    assert!(bench.icon(&nested(50), &plain()).is_ok());
    assert!(is_refused(&bench.on("this is not xml", &plain())));
    let missing = GlyphSource::Path(bench.scratch.path().join("missing.svg"));
    assert!(is_refused(&compose(
        &bench.folder,
        Some(&missing),
        &plain()
    )));
    Ok(())
}

#[test]
fn png_headers_are_checked_before_decoding() -> TestResult {
    let bench = Bench::new("png")?;
    let good = image(16, 16, (0.0, 0.0, 0.0, 1.0))?;
    let mut huge = good.clone();
    let side = MAX_IMAGE_SIDE + 1;
    huge[16..20].copy_from_slice(&side.to_be_bytes());
    let mut other = good.clone();
    other[12..16].copy_from_slice(b"IDAT");
    let cases: [(&str, &[u8]); 4] = [
        ("huge", &huge),
        ("other", &other),
        ("short", &good[..10]),
        ("cut", &good[..20]),
    ];
    for (name, data) in cases {
        assert!(
            is_refused(&bench.icon_of(data, &GlyphStyle::new(RED))),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn tinting_recolors_every_paint_and_keeps_the_shape() -> TestResult {
    let bench = Bench::new("tint")?;
    let icon = |body: &str| -> Result<String, Failure> {
        inner(&bench.icon(&glyph(body), &GlyphStyle::new(RED))?)
    };
    let stroke =
        icon("<path d=\"M2 2h12v12H2z\" fill=\"none\" stroke=\"#000000\" stroke-width=\"2\"/>")?;
    assert!(stroke.contains("fill=\"none\"") && stroke.contains(&format!("stroke=\"{RED}\"")));
    let style = icon("<path d=\"M0 0h16v16H0z\" style=\"fill:#000000;opacity:0.5;stroke:none\"/>")?;
    assert!(style.contains(&format!("fill:{RED}")) && style.contains("opacity:0.5"));
    assert!(style.contains("stroke:none"));
    let sheet = icon("<style>.a{fill:#123456}</style><path class=\"a\" d=\"M0 0h16v16H0z\"/>")?;
    assert!(!sheet.contains("#123456"));
    let own = glyph("<path d=\"M0 0h16v16H0z\" fill=\"#123456\"/>");
    let kept = bench.icon(&own, &untouched())?;
    assert!(inner(&kept)?.contains("fill=\"#123456\"") && !inner(&kept)?.contains(DARK));
    let mask = "<mask id=\"m\"><rect width=\"16\" height=\"16\" fill=\"#fff\"/><rect x=\"5\" y=\"5\" width=\"6\" height=\"6\" fill=\"#000\"/></mask><path mask=\"url(#m)\" d=\"M0 0h16v16H0z\"/>";
    let masked = bench.icon(&glyph(mask), &GlyphStyle::new(DARK))?;
    assert!(shows(&masked, 54, 66, DARK)? && shows(&masked, 64, 76, "#3366cc")?);
    let black = image(16, 16, (0.0, 0.0, 0.0, 1.0))?;
    let filtered = bench.icon_of(&black, &GlyphStyle::new(GREEN))?;
    assert!(filtered.contains("feFlood") && shows(&filtered, 60, 76, GREEN)?);
    assert!(!bench.icon_of(&black, &untouched())?.contains("feFlood"));
    let alone = String::from_utf8(colored_svg(own.as_bytes(), RED)?)?;
    assert!(alone.contains(RED) && !alone.contains("#123456"));
    Ok(())
}

#[test]
fn nothing_active_or_external_survives() -> TestResult {
    let bench = Bench::new("active")?;
    let hostile = glyph(
        "<image xlink:href=\"file:///etc/passwd\" width=\"16\" height=\"16\"/><image href=\"https://example.org/x.png\" width=\"16\" height=\"16\"/><script>alert(1)</script><foreignObject width=\"1\" height=\"1\"/><path id=\"p\" d=\"M0 0h1v1z\"/><use href=\"#p\"/>",
    );
    for style in [GlyphStyle::new(RED), untouched()] {
        let svg = bench.icon(&hostile, &style)?;
        let everything = format!("{svg}{}", inner(&svg)?);
        for forbidden in ["/etc/passwd", "example.org", "script", "foreignObject"] {
            assert!(!everything.contains(forbidden), "{forbidden}");
        }
        assert!(everything.contains("href=\"#p\""));
    }
    let sheet = "<style>@import url(\"http://127.0.0.1:9/a.css\"); @import \"file:///etc/hostname\"; rect{fill:url(http://127.0.0.1:9/b.svg#x) red}</style>";
    let folder = full_folder(
        "fill=\"url(http://127.0.0.1:9/c.svg#y)\" filter=\"url(file:///etc/x.svg#f)\" style=\"fill:url(file:///etc/hostname)\"",
        sheet,
    );
    let base = plain_folder("#3366cc").replacen("viewBox", "xml:base=\"file:///etc/\" viewBox", 1);
    for folder in [folder, base] {
        let svg = bench.on(&folder, &GlyphStyle::new(RED))?;
        for forbidden in ["127.0.0.1", "/etc", "@import", "xml:base"] {
            assert!(!svg.contains(forbidden), "{forbidden}");
        }
    }
    Ok(())
}

#[test]
fn disguised_references_are_found() -> TestResult {
    let bench = Bench::new("disguised")?;
    let active = "<rect width=\"9\" height=\"9\" onclick=\"evil()\"/><a href=\"#p\"><set attributeName=\"href\" to=\"file:///etc/passwd\"/><animate attributeName=\"xlink:href\" values=\"file:///etc/passwd\"/></a><animate attributeName=\"fill\" to=\"#fff\"/>";
    let sheet = "<style>a{}<b/>@import url(http://127.0.0.1:9/x.css);p{}</style><style>@\\69mport \"http://127.0.0.1:9/a\";</style>";
    let escaped = "style=\"fill:u\\72l(http://127.0.0.1:9/a);font-family:'A\\,B'\"";
    let svg = bench.on(
        &full_folder(escaped, &format!("{active}{sheet}")),
        &untouched(),
    )?;
    for forbidden in ["evil", "passwd", "127.0.0.1", "import"] {
        assert!(!svg.contains(forbidden), "{forbidden}: {svg}");
    }
    assert!(svg.contains("attributeName=\"fill\"") && svg.contains("p{}"));
    let harmless = "<text style=\"font-family:'A\\,B \\41 '\">a</text>";
    let svg = bench.on(&full_folder("", harmless), &untouched())?;
    assert!(svg.contains("'A\\,B \\41 '"));
    let sheet = "<style>p{content:'\\41 '}</style>";
    assert!(
        bench
            .on(&full_folder("", sheet), &untouched())?
            .contains("'\\41 '")
    );
    Ok(())
}

#[test]
fn entities_are_accepted_until_they_explode() -> TestResult {
    let bench = Bench::new("entities")?;
    let with = |entities: &str, body: &str| format!("<!DOCTYPE svg [{entities}]>{}", glyph(body));
    let square = "<path d=\"M0 0h16v16H0z\" fill=\"&c;\"/>";
    let usual = with("<!ENTITY c \"#00ff00\">", square);
    assert!(shows(&bench.icon(&usual, &untouched())?, 64, 76, GREEN)?);
    let long = "a".repeat(200_000);
    let many = "<x/>".repeat(100);
    let bombs = [
        with(
            &format!("<!ENTITY a \"{long}\">"),
            &format!("<title>{}</title>", "&a;".repeat(50)),
        ),
        with(&format!("<!ENTITY a '{many}'>"), &"&a;".repeat(300)),
        with(
            "<!ENTITY o \"<g>\"><!ENTITY c \"</g>\">",
            &("&o;".repeat(50_000) + &"&c;".repeat(50_000)),
        ),
        with(
            &format!(
                "<!ENTITY a \"{long}\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;\"><!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;\">"
            ),
            "<title>&c;</title>",
        ),
    ];
    for bomb in &bombs {
        assert!(bomb.len() < 700_000);
        assert!(
            is_refused(&bench.icon(bomb, &GlyphStyle::new(DARK))),
            "{bomb:.60}"
        );
        assert!(
            is_refused(&bench.on(bomb, &GlyphStyle::new(DARK))),
            "{bomb:.60}"
        );
    }
    Ok(())
}

#[test]
fn costly_files_do_not_freeze_the_program() -> TestResult {
    let bench = Bench::new("costly")?;
    let attributes =
        |count: usize| -> String { (0..count).map(|number| format!(" a{number}='1'")).collect() };
    let wide = |count| glyph(&format!("<path d=\"M0 0h16v16H0z\"{}/>", attributes(count)));
    let several = "<path d='M0 0h16v16H0z'/>".repeat(1500);
    assert!(bench.icon(&glyph(&several), &GlyphStyle::new(DARK)).is_ok());
    assert!(bench.icon(&wide(900), &GlyphStyle::new(DARK)).is_ok());
    let started = std::time::Instant::now();
    assert!(is_refused(
        &bench.icon(&wide(60_000), &GlyphStyle::new(DARK))
    ));
    let body = |style: String| full_folder(&format!("style=\"{style}\""), "");
    let unclosed = bench.on(&body("url(".repeat(400_000)), &untouched())?;
    assert!(unclosed.contains("url(url("));
    let spaced = body(format!("fill:url({}#a)", " ".repeat(1_500_000)));
    assert!(bench.on(&spaced, &untouched())?.contains("#a)"));
    assert!(started.elapsed().as_secs() < 5);
    Ok(())
}

#[test]
fn an_element_without_namespace_stays_valid() -> TestResult {
    let bench = Bench::new("namespace")?;
    let square = "<path xmlns=\"\" d=\"M0 0h16v16H0z\" fill=\"#00ff00\"/>";
    let svg = bench.icon(&glyph(square), &untouched())?;
    assert!(!inner(&svg)?.contains("xmlns:ns") && shows(&svg, 64, 76, GREEN)?);
    let folder = format!("{OPEN} viewBox=\"0 0 16 16\">{square}</svg>");
    assert!(shows(
        &bench.on(&folder, &GlyphStyle::new(DARK))?,
        5,
        5,
        GREEN
    )?);
    let mut wide: Vec<u8> = Vec::new();
    for unit in glyph(square).encode_utf16() {
        wide.extend(unit.to_be_bytes());
    }
    assert_eq!(bench.icon_of(&wide, &untouched())?, svg);
    Ok(())
}

#[test]
fn folder_and_pictogram_never_affect_each_other() -> TestResult {
    let bench = Bench::new("apart")?;
    let gradient = |id: &str, color: &str| {
        format!("<linearGradient id=\"{id}\"><stop stop-color=\"{color}\"/></linearGradient>")
    };
    for reference in ["url(#a)", "url( #a )", "url('#a')"] {
        let both = gradient("a", GREEN) + &gradient("f-a", "#ff0000");
        let svg = bench.on(
            &full_folder(&format!("fill=\"{reference}\""), &both),
            &GlyphStyle::new(DARK),
        )?;
        assert!(shows(&svg, 5, 5, GREEN)?, "{reference}");
    }
    let clip = "<clipPath id=\"fff\"><rect width=\"128\" height=\"128\"/></clipPath>";
    let svg = bench.on(
        &full_folder("fill=\"#fff\" clip-path=\"url(#fff)\"", clip),
        &GlyphStyle::new(DARK),
    )?;
    assert!(shows(&svg, 5, 5, "#ffffff")?);
    let sheet = "<style>path{fill:#ff0000}</style>";
    let svg = bench.on(
        &full_folder("fill=\"#3366cc\"", sheet),
        &GlyphStyle::new(DARK),
    )?;
    assert!(shows(&svg, 64, 76, DARK)?);
    let own = glyph(
        "<style>.st0{fill:#00ff00} svg > rect{display:none}</style><path class=\"st0\" d=\"M0 0h16v16H0z\"/>",
    );
    let svg = bench.icon(&own, &untouched())?;
    assert!(shows(&svg, 10, 100, "#3366cc")? && shows(&svg, 64, 76, GREEN)?);
    let root = full_folder("", "").replacen("viewBox", "fill=\"#00ff00\" viewBox", 1);
    assert!(shows(
        &bench.on(&root, &GlyphStyle::new(DARK))?,
        5,
        5,
        GREEN
    )?);
    let taken = "<filter id=\"custicon-folder-tint\"/>";
    let svg = bench.on(&full_folder("fill=\"#3366cc\"", taken), &tinted(RED))?;
    let mut found = identifiers(&svg);
    found.sort();
    assert_eq!(found, ["custicon-folder-tint", "custicon-folder-tint-2"]);
    assert!(svg.contains("filter=\"url(#custicon-folder-tint-2)\""));
    let svg = bench.icon_of(&image(16, 16, (0.0, 0.0, 0.0, 1.0))?, &tinted(RED))?;
    let mut found = identifiers(&svg);
    found.sort();
    assert_eq!(found, ["custicon-folder-tint", "custicon-tint"]);
    Ok(())
}

#[test]
fn a_folder_tint_keeps_shading_gaps_and_the_file() -> TestResult {
    let bench = Bench::new("folder-tint")?;
    let before = fs::read(&bench.folder)?;
    let svg = bench.icon(&plain_glyph(), &tinted(RED))?;
    let (red, green, blue, alpha) = look(&svg, 20, 100)?;
    assert!(red > blue + 0.2 && red > green + 0.2 && alpha == 1.0);
    assert!(shows(&svg, 64, 76, GREEN)? && look(&svg, 2, 2)?.3 == 0.0);
    assert_eq!(fs::read(&bench.folder)?, before);
    let halves = format!(
        "{OPEN} viewBox=\"0 0 128 128\"><rect width=\"64\" height=\"128\" fill=\"#203060\"/><rect x=\"64\" width=\"64\" height=\"128\" fill=\"#a0c0f0\"/></svg>"
    );
    let svg = bench.on(&halves, &tinted(RED))?;
    let (dark, light) = (look(&svg, 10, 120)?, look(&svg, 120, 120)?);
    assert!(light.0 + light.1 + light.2 > dark.0 + dark.1 + dark.2 + 0.5);
    assert!(dark.0 > dark.2 && light.0 > light.2);
    let pieces = format!(
        "{OPEN} viewBox=\"0 0 128 128\"><rect x=\"8\" y=\"16\" width=\"40\" height=\"40\" fill=\"#3366cc\"/><rect x=\"80\" y=\"80\" width=\"40\" height=\"40\" fill=\"#3366cc\"/></svg>"
    );
    let svg = bench.on(&pieces, &tinted(RED))?;
    let alphas = [
        look(&svg, 100, 30)?.3,
        look(&svg, 20, 100)?.3,
        look(&svg, 110, 110)?.3,
    ];
    assert_eq!(alphas, [0.0, 0.0, 1.0]);
    let sample = String::from_utf8(tinted_folder_svg(&bench.folder, RED, false)?)?;
    assert!(sample.contains("feBlend") && look(&sample, 20, 100)?.0 > 0.5);
    assert!(is_refused(&tinted_folder_svg(&bench.folder, "red", false)));
    Ok(())
}

fn hue_of(color: &str) -> Result<(f64, f64), Failure> {
    let (red, green, blue) = parse_hex(color).ok_or("not a color")?;
    let (hue, lightness, _) = custicon::color::rgb_to_hls(red, green, blue);
    Ok((hue, lightness))
}

fn fills<'a>(document: &'a Document<'a>) -> Vec<&'a str> {
    let nodes = document.descendants().filter(Node::is_element);
    nodes.filter_map(|node| node.attribute("fill")).collect()
}

#[test]
fn a_flat_tint_rewrites_the_colors_themselves() -> TestResult {
    let bench = Bench::new("flat")?;
    let path = bench.scratch.path().join("flat.svg");
    let flat = |folder: &str| -> Result<String, Failure> {
        fs::write(&path, folder)?;
        Ok(String::from_utf8(tinted_folder_svg(&path, RED, true)?)?)
    };
    let body = |body: &str| format!("{OPEN} width=\"64\" height=\"64\">{body}</svg>");
    let svg = flat(&body(
        "<rect fill=\"#3daee9\"/><rect fill=\"#2980b9\"/><rect fill=\"#ffffff\"/><rect fill=\"#000\"/>",
    ))?;
    let document = Document::parse(&svg)?;
    let found = fills(&document);
    for (fill, original) in found.iter().zip(["#3daee9", "#2980b9"]) {
        let (hue, lightness) = hue_of(fill)?;
        assert!((hue - hue_of(RED)?.0).abs() < 0.01, "{fill}");
        assert!((lightness - hue_of(original)?.1).abs() < 0.01, "{fill}");
    }
    assert_ne!(found[0], found[1]);
    assert_eq!(found[2..], ["#ffffff", "#000000"]);
    let svg = flat(&body(
        "<style>.a{fill:#3daee9;color:#2980b9}</style><style id=\"mine\">.b{fill:#3daee9}</style><rect style=\"fill:#08f;opacity:.5\"/>",
    ))?;
    for old in ["#3daee9", "#2980b9", "#08f", "feBlend"] {
        assert!(!svg.contains(old), "{old}");
    }
    assert!(svg.contains("opacity:.5") && svg.contains("id=\"mine\""));
    let svg = flat(&body(
        "<style id=\"current-color-scheme\">.a{color:#3daee9}</style><path class=\"a\" style=\"fill:currentColor\"/>",
    ))?;
    assert!(!svg.contains("current-color-scheme") && svg.contains("currentColor"));
    let fallbacks = [
        "<rect fill=\"currentColor\"/><rect fill=\"red\"/>",
        "<filter id=\"f\"/><rect fill=\"#3daee9\"/>",
        "<image href=\"data:image/png;base64,AAAA\" width=\"8\" height=\"8\"/><rect fill=\"#3daee9\"/>",
        "<image href=\"data:image/jpeg;base64,AAAA\" width=\"8\" height=\"8\"/>",
    ];
    for fallback in fallbacks {
        assert!(flat(&body(fallback))?.contains("feBlend"), "{fallback}");
    }
    let style = GlyphStyle {
        flat_tint: true,
        ..GlyphStyle::new(DARK)
    };
    let svg = bench.icon(&plain_glyph(), &style)?;
    assert!(svg.contains("#3366cc") && !svg.contains("feBlend"));
    let svg = bench.icon(
        &plain_glyph(),
        &GlyphStyle {
            flat_tint: true,
            ..tinted(RED)
        },
    )?;
    assert!(!svg.contains("#3366cc") && !svg.contains("feBlend"));
    Ok(())
}

#[test]
fn a_flat_tint_recolors_a_png_folder() -> TestResult {
    let bench = Bench::new("flat-png")?;
    let path = bench.scratch.path().join("folder.png");
    fs::write(&path, image(8, 8, (0.24, 0.68, 0.91, 0.5))?)?;
    let svg = String::from_utf8(tinted_folder_svg(&path, RED, true)?)?;
    assert!(!svg.contains("feBlend"));
    let document = Document::parse(&svg)?;
    let mut nodes = document.descendants();
    let href = nodes.find_map(|node| node.attribute((XLINK, "href")).or(node.attribute("href")));
    let data = href
        .and_then(|href| href.split_once(','))
        .ok_or("no image")?
        .1;
    let raster = raster_from_png(&STANDARD.decode(data)?, 8)?;
    let (red, green, blue, alpha) = raster.pixel(1, 1);
    assert!(red > green && red > blue && (alpha - 0.5).abs() < 0.01);
    assert_eq!(raster.pixel(7, 1).3, 0.0);
    let plain = compose(
        &path,
        None,
        &GlyphStyle {
            badge: Some(Badge::new(GlyphSource::Bytes(plain_glyph().into_bytes()))),
            ..GlyphStyle::new(RED)
        },
    )?;
    assert!(plain.contains("viewBox=\"0 0 8 8\"") && plain.contains("data:image/png;base64,"));
    Ok(())
}

#[test]
fn a_badge_is_a_disc_in_its_corner() -> TestResult {
    let bench = Bench::new("badge")?;
    let plain = bench.icon(&plain_glyph(), &GlyphStyle::new("#ffffff"))?;
    assert!(!plain.contains("<circle"));
    let badge = |corner: &str, size: f64, color: &str| GlyphStyle {
        badge: Some(Badge {
            corner: corner.to_owned(),
            size,
            color: color.to_owned(),
            ..Badge::new(GlyphSource::Bytes(plain_glyph().into_bytes()))
        }),
        ..GlyphStyle::new("#ffffff")
    };
    let disc = |svg: &str| -> Result<(f64, f64, f64), Failure> {
        let document = Document::parse(svg)?;
        let mut nodes = document.descendants();
        let circle = nodes
            .find(|node| node.tag_name().name() == "circle")
            .ok_or("no disc")?;
        let read = |name: &str| -> Result<f64, Failure> {
            Ok(circle.attribute(name).ok_or("incomplete")?.parse()?)
        };
        Ok((read("cx")?, read("cy")?, read("r")?))
    };
    for corner in BADGE_CORNERS {
        for size in [0.15, 0.3, 0.5] {
            let svg = bench.icon(&plain_glyph(), &badge(corner, size, BADGE_DEFAULT_COLOR))?;
            let (x, y, radius) = disc(&svg)?;
            assert_eq!(
                (x < 64.0, y < 64.0),
                (corner.ends_with('l'), corner.starts_with('t')),
                "{corner}"
            );
            assert!(x - radius >= 0.0 && x + radius <= 128.0, "{corner} {size}");
            assert!(y - radius >= 0.0 && y + radius <= 128.0, "{corner} {size}");
            let from_top = (y - radius) / 128.0;
            let gap = if corner.starts_with('t') {
                from_top
            } else {
                1.0 - (y + radius) / 128.0
            };
            let wanted = if corner.starts_with('t') { 0.12 } else { 0.03 };
            assert!((gap - wanted).abs() < 1e-6, "{corner}: {gap}");
            assert!(shows(
                &svg,
                (x + radius * 0.85) as usize,
                y as usize,
                BADGE_DEFAULT_COLOR
            )?);
            let found = placement(&svg)?;
            assert!(
                (found[0] - x).abs() < 1e-3 && (found[1] - y).abs() < 1e-3,
                "{corner}"
            );
        }
    }
    let radius = |size: f64| -> Result<f64, Failure> {
        Ok(disc(&bench.icon(&plain_glyph(), &badge("br", size, RED))?)?.2)
    };
    assert!(close(radius(0.4)?, radius(0.2)? * 2.0));
    for (color, wanted) in [
        ("#e62d42", "#ffffff"),
        ("#000000", "#ffffff"),
        ("#3a944a", "#ffffff"),
        ("#ffffff", "#241f31"),
        ("#f6d32d", "#241f31"),
    ] {
        let documents = embedded(&bench.icon(&plain_glyph(), &badge("br", 0.3, color))?)?;
        let last = documents.last().ok_or("no badge")?;
        assert!(last.contains(wanted), "{color}");
    }
    let start = plain.find("<g").ok_or("no group")?;
    let group = plain[start..].trim_end().trim_end_matches("</svg>");
    assert!(
        bench
            .icon(&plain_glyph(), &badge("br", 0.3, RED))?
            .contains(group)
    );
    Ok(())
}

#[test]
fn the_automatic_color_follows_the_visible_face() -> TestResult {
    let folder = |attributes: &str| full_folder(attributes, "").into_bytes();
    let color = |attributes: &str| auto_glyph_color(&folder(attributes), "folder.svg");
    let opaque = color("fill=\"#3584e4\"")?;
    assert!(is_hex_color(&opaque));
    let (hue, lightness) = hue_of(&opaque)?;
    assert!((hue - hue_of("#3584e4")?.0).abs() < 0.03 && lightness < hue_of("#3584e4")?.1);
    assert!(is_hex_color(&color("fill=\"#3584e4\" opacity=\"0.98\"")?));
    assert!(is_refused(&color("fill=\"#3584e4\" opacity=\"0.02\"")));
    Ok(())
}

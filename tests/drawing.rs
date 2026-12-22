mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use adw::prelude::*;
use custicon::config::resources;
use custicon::preferences::WindowState;
use custicon::ui::symbolic::{SymbolicSvg, clear_cache, hex_of};
use custicon::ui::windowstate::initial_state;
use gtk::prelude::SymbolicPaintableExt;
use gtk::{gdk, gsk};
use support::{Scratch, TestResult};

const SIZE: i32 = 24;
const SQUARE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><rect width=\"8\" height=\"8\"/></svg>";
const EMPTY: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"/>";

fn state(width: i64, height: i64, maximized: bool) -> WindowState {
    WindowState {
        width,
        height,
        maximized,
    }
}

#[test]
fn a_window_always_fits_the_screen() {
    let screen = Some((1920, 1080));
    let cases = [
        (None, screen, state(960, 680, false)),
        (None, None, state(960, 680, false)),
        (None, Some((800, 600)), state(736, 552, false)),
        (Some(state(1200, 900, true)), screen, state(1200, 900, true)),
        (
            Some(state(5000, 900, false)),
            screen,
            state(1766, 900, false),
        ),
        (
            Some(state(900, 5000, false)),
            screen,
            state(900, 993, false),
        ),
        (
            Some(state(5000, 4000, false)),
            None,
            state(5000, 4000, false),
        ),
        (Some(state(20, 10, false)), screen, state(360, 360, false)),
        (None, Some((100, 100)), state(360, 360, false)),
    ];
    for (remembered, screen, expected) in cases {
        assert_eq!(initial_state(remembered, screen), expected);
    }
}

fn color(text: &str) -> Result<gdk::RGBA, Box<dyn Error>> {
    Ok(gdk::RGBA::parse(text)?)
}

fn drawn(icon: &SymbolicSvg, colors: Option<&[gdk::RGBA]>) -> Option<gsk::RenderNode> {
    let snapshot = gtk::Snapshot::new();
    let side = f64::from(SIZE);
    match colors {
        Some(colors) => icon.snapshot_symbolic(&snapshot, side, side, colors),
        None => icon.snapshot(&snapshot, side, side),
    }
    snapshot.to_node()
}

fn texture(node: Option<gsk::RenderNode>) -> Result<gdk::Texture, Box<dyn Error>> {
    let node = node.ok_or("nothing is drawn")?;
    let node = node.downcast::<gsk::TextureNode>();
    Ok(node.map_err(|_| "another kind of drawing")?.texture())
}

fn shown_color(texture: &gdk::Texture) -> Option<[u8; 3]> {
    let side = texture.width() as usize;
    let mut pixels = vec![0; side * side * 4];
    texture.download(&mut pixels, side * 4);
    let mut opaque = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] == 255);
    opaque.next().map(|pixel| [pixel[2], pixel[1], pixel[0]])
}

fn the_given_color_is_used(folder: &Path) -> TestResult {
    let orange = color("#ff8800")?;
    for name in ["phosphor/camera", "emoji/cat", "brands/github"] {
        let icon = SymbolicSvg::new(&resources().join(format!("{name}.svg")), SIZE);
        assert_eq!(
            (icon.intrinsic_width(), icon.intrinsic_height()),
            (SIZE, SIZE)
        );
        let texture = texture(drawn(&icon, Some(&[orange])))?;
        assert_eq!(texture.width(), SIZE * 2);
        assert_eq!(shown_color(&texture), Some([255, 136, 0]), "{name}");
    }
    assert_eq!(hex_of(&color("#0a141e")?), "#0a141e");
    let square = folder.join("square.svg");
    fs::write(&square, SQUARE)?;
    let icon = SymbolicSvg::new(&square, SIZE);
    let faded = drawn(&icon, Some(&[orange.with_alpha(0.5)])).ok_or("nothing is drawn")?;
    let faded = faded
        .downcast::<gsk::OpacityNode>()
        .map_err(|_| "no opacity")?;
    assert!((faded.opacity() - 0.5).abs() < 0.01);
    fs::write(folder.join("broken.svg"), "not a drawing")?;
    for name in ["broken.svg", "missing.svg"] {
        let icon = SymbolicSvg::new(&folder.join(name), SIZE);
        assert!(drawn(&icon, Some(&[orange])).is_none(), "{name}");
    }
    Ok(())
}

fn a_drawing_is_kept_until_the_sets_change(folder: &Path) -> TestResult {
    let path = folder.join("changing.svg");
    fs::write(&path, SQUARE)?;
    let icon = SymbolicSvg::new(&path, SIZE);
    let colors = [color("#ff8800")?];
    let first = texture(drawn(&icon, Some(&colors)))?;
    fs::write(&path, EMPTY)?;
    assert_eq!(texture(drawn(&icon, Some(&colors)))?, first);
    let other = texture(drawn(&icon, Some(&[color("#0000ff")?])))?;
    assert_eq!(shown_color(&other), None);
    clear_cache();
    assert_eq!(shown_color(&texture(drawn(&icon, Some(&colors)))?), None);
    Ok(())
}

fn the_default_color_follows_the_style() -> TestResult {
    let icon = SymbolicSvg::new(&resources().join("phosphor/camera.svg"), SIZE);
    let manager = adw::StyleManager::default();
    for (scheme, expected) in [
        (adw::ColorScheme::ForceLight, [46, 52, 54]),
        (adw::ColorScheme::ForceDark, [238, 238, 236]),
    ] {
        manager.set_color_scheme(scheme);
        let texture = texture(drawn(&icon, None))?;
        assert_eq!(shown_color(&texture), Some(expected));
    }
    Ok(())
}

#[test]
fn pictograms_are_drawn() -> TestResult {
    if adw::init().is_err() {
        assert!(
            std::env::var_os("CUSTICON_REQUIRE_DISPLAY").is_none(),
            "no display"
        );
        return Ok(());
    }
    let scratch = Scratch::new("drawing")?;
    the_given_color_is_used(scratch.path())?;
    a_drawing_is_kept_until_the_sets_change(scratch.path())?;
    the_default_color_follows_the_style()
}

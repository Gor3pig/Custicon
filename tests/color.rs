use custicon::color::{darker_shade, format_hex, hls_to_rgb, is_hex_color, parse_hex, rgb_to_hls};

#[test]
fn the_pictogram_is_a_darker_shade_of_the_folder() {
    let shades = [
        ("#000000", "#000000"),
        ("#ffffff", "#bdbdbd"),
        ("#808080", "#5f5f5f"),
        ("#ff0000", "#bd0000"),
        ("#ffff00", "#bdbd00"),
        ("#00ff00", "#00bd00"),
        ("#00ffff", "#00bdbd"),
        ("#0000ff", "#0000bd"),
        ("#ff00ff", "#bd00bd"),
        ("#3584e4", "#0f5fc1"),
        ("#a4caee", "#4397e6"),
        ("#e66100", "#aa4800"),
        ("#ffbb80", "#ff861c"),
        ("#9141ac", "#6e2b84"),
        ("#33d17a", "#1ca459"),
        ("#f6d32d", "#d7b200"),
        ("#102030", "#0a1825"),
        ("#e01b24", "#af0b13"),
    ];
    for (face, shade) in shades {
        let found = parse_hex(face).map(|color| format_hex(darker_shade(color)));
        assert_eq!(found.as_deref(), Some(shade), "{face}");
    }
}

#[test]
fn every_color_survives_both_conversions() {
    for red in (0..=255).step_by(15) {
        for green in (0..=255).step_by(15) {
            for blue in (0..=255).step_by(15) {
                let color = [red, green, blue].map(|channel| f64::from(channel) / 255.0);
                let (hue, lightness, saturation) = rgb_to_hls(color[0], color[1], color[2]);
                assert!(
                    [hue, lightness, saturation]
                        .iter()
                        .all(|value| (0.0..=1.0 + 1e-9).contains(value))
                );
                let found: [f64; 3] = hls_to_rgb(hue, lightness, saturation).into();
                let is_close = found
                    .iter()
                    .zip(color)
                    .all(|(found, wanted)| (found - wanted).abs() < 1e-9);
                assert!(is_close, "{color:?} became {found:?}");
            }
        }
    }
}

#[test]
fn a_color_is_written_as_six_digits() {
    assert_eq!(format_hex((1.5, -0.2, 0.5)), "#ff0080");
    assert_eq!(
        parse_hex("#FF0080").map(format_hex).as_deref(),
        Some("#ff0080")
    );
    for text in [
        "", "#fff", "ff0080", "#ff00800", "#gg0080", "#ff008é", " #ff0080",
    ] {
        assert!(!is_hex_color(text) && parse_hex(text).is_none(), "{text:?}");
    }
}

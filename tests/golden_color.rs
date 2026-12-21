mod support;

use std::fs;

use custicon::color::{darker_shade, format_hex, is_hex_color, parse_hex};
use serde_json::Value;
use support::{TestResult, golden_dir};

#[test]
fn color_helpers_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures: Value =
        serde_json::from_str(&fs::read_to_string(root.join("fixtures-texte.json"))?)?;
    let colors = fixtures["divers"]["color"].as_object().ok_or("colors")?;
    for (input, expected) in colors {
        let parsed = parse_hex(input).ok_or("parse")?;
        let channels = expected[0].as_array().ok_or("channels")?;
        let reference: Vec<f64> = channels.iter().filter_map(Value::as_f64).collect();
        assert_eq!(
            vec![parsed.0, parsed.1, parsed.2],
            reference,
            "parse {input}"
        );
        assert_eq!(
            format_hex(darker_shade(parsed)),
            expected[1].as_str().ok_or("hex")?,
            "shade {input}"
        );
    }
    for (input, expected) in fixtures["divers"]["is_hex"].as_object().ok_or("flags")? {
        assert_eq!(
            is_hex_color(input),
            expected.as_bool().ok_or("bool")?,
            "is_hex {input:?}"
        );
    }
    Ok(())
}

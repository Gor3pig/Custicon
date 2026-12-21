mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use custicon::compose::{Badge, GlyphSource, GlyphStyle, compose, number, parse_length};
use custicon::css::{recolor_style, strip_css};
use serde_json::Value;
use support::{TestResult, golden_dir, sha256_hex};

const FOLDER_TINT_BLUE: &str = "#1c71d8";

fn read_json(path: &Path) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

fn named_style(label: &str, entries: &Path) -> Result<GlyphStyle, Box<dyn Error>> {
    let badge_glyph = GlyphSource::Path(entries.join("glyph-badge.svg"));
    let mut style = GlyphStyle::new("#241f31");
    match label {
        "defaut" => {}
        "petit" => style.size = 0.6,
        "grand-decale" => {
            style.color = "#c01c28".to_owned();
            style.size = 1.5;
            style.offset_x = 0.05;
            style.offset_y = -0.03;
        }
        "sans-teinte" => style.tint = false,
        "teinte-dossier" => style.folder_tint = Some("#e01b24".to_owned()),
        "teinte-plate" => {
            style.folder_tint = Some("#33d17a".to_owned());
            style.flat_tint = true;
        }
        "pastille" => style.badge = Some(Badge::new(badge_glyph)),
        "pastille-haut-gauche" => {
            style.color = "#ffffff".to_owned();
            style.folder_tint = Some("#1c71d8".to_owned());
            let mut badge = Badge::new(badge_glyph);
            badge.color = "#e01b24".to_owned();
            badge.corner = "tl".to_owned();
            badge.size = 0.4;
            style.badge = Some(badge);
        }
        other => return Err(format!("unknown style {other}").into()),
    }
    Ok(style)
}

fn glyph_source(entries: &Path, file: &str) -> Result<GlyphSource, Box<dyn Error>> {
    let path = entries.join(file);
    if path.extension().is_some_and(|extension| extension == "png") {
        Ok(GlyphSource::Bytes(fs::read(path)?))
    } else {
        Ok(GlyphSource::Path(path))
    }
}

#[test]
fn composed_icons_match_the_reference_bytes() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let entries = root.join("entrees");
    let manifest = read_json(&root.join("manifeste.json"))?;
    let cases = manifest["cases"].as_array().ok_or("no cases")?;
    let mut failures = Vec::new();
    for case in cases {
        let theme = case["theme"].as_str().ok_or("theme")?;
        let glyph_label = case["glyph"].as_str().ok_or("glyph")?;
        let style_label = case["style"].as_str().ok_or("style")?;
        let folder_file = manifest["folders"][theme]["file"]
            .as_str()
            .ok_or("folder")?;
        let glyph = if glyph_label == "aucun" {
            None
        } else {
            let file = manifest["glyphs"][glyph_label]
                .as_str()
                .ok_or("glyph file")?;
            Some(glyph_source(&entries, file)?)
        };
        let style = named_style(style_label, &entries)?;
        let svg = compose(&entries.join(folder_file), glyph.as_ref(), &style)?;
        if sha256_hex(svg.as_bytes()) != case["svg_sha256"].as_str().ok_or("hash")? {
            failures.push(case["case"].as_str().unwrap_or("?").to_owned());
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches: {failures:?}",
        failures.len()
    );
    assert_eq!(cases.len(), 70);
    Ok(())
}

fn outcome_matches(
    expected: &Value,
    actual: Result<Vec<u8>, custicon::error::CusticonError>,
) -> Option<String> {
    match actual {
        Ok(bytes) => {
            let (Some(hash), Some(length)) = (expected["ok"].as_str(), expected["length"].as_u64())
            else {
                return Some("succeeded where the reference failed".to_owned());
            };
            if hash == sha256_hex(&bytes) && length == bytes.len() as u64 {
                None
            } else {
                Some("different output".to_owned())
            }
        }
        Err(error) => match expected["err"].as_str() {
            Some(kind) if kind == error.kind() => None,
            _ => Some(format!("unexpected error: {error}")),
        },
    }
}

#[test]
fn hostile_and_unusual_documents_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let entries = root.join("entrees");
    let fixtures = read_json(&root.join("fixtures-xml.json"))?;
    let folder_ref = entries.join("folder-Adwaita.svg");
    let heart = GlyphSource::Bytes(fs::read(entries.join("glyph-phosphor.svg"))?);
    let scratch = std::env::temp_dir().join(format!("custicon-golden-{}", std::process::id()));
    fs::create_dir_all(&scratch)?;
    let document_path = scratch.join("doc.svg");
    let mut failures = Vec::new();
    let docs = fixtures["docs"].as_object().ok_or("docs")?;
    for (key, expected) in docs {
        let (label, mode) = key.split_once('/').ok_or("key")?;
        let data = fs::read(root.join("entrees-xml").join(format!("{label}.bin")))?;
        fs::write(&document_path, &data)?;
        let mut style = GlyphStyle::new("#241f31");
        let actual = match mode {
            "glyphe-teinte" => compose(&folder_ref, Some(&GlyphSource::Bytes(data)), &style),
            "glyphe-sans-teinte" => {
                style.tint = false;
                compose(&folder_ref, Some(&GlyphSource::Bytes(data)), &style)
            }
            "dossier" => compose(&document_path, Some(&heart), &style),
            "dossier-teinte" => {
                style.folder_tint = Some("#e01b24".to_owned());
                compose(&document_path, Some(&heart), &style)
            }
            "dossier-teinte-plate" => {
                style.folder_tint = Some("#33d17a".to_owned());
                style.flat_tint = true;
                compose(&document_path, Some(&heart), &style)
            }
            "dossier-svg-teinte" => {
                custicon::compose::tinted_folder_svg(&document_path, FOLDER_TINT_BLUE, false)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            }
            "dossier-svg-plat" => {
                custicon::compose::tinted_folder_svg(&document_path, FOLDER_TINT_BLUE, true)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            }
            "pastille-glyphe" => {
                style.badge = Some(Badge::new(GlyphSource::Bytes(data)));
                compose(&folder_ref, None, &style)
            }
            other => return Err(format!("unknown mode {other}").into()),
        };
        if let Some(problem) = outcome_matches(expected, actual.map(String::into_bytes)) {
            failures.push(format!("{key}: {problem}"));
        }
    }
    fs::remove_dir_all(&scratch)?;
    assert!(
        failures.is_empty(),
        "{} mismatches, first: {:?}",
        failures.len(),
        failures.iter().take(15).collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn small_helpers_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-xml.json"))?;
    let small = &fixtures["petits"];
    for (input, expected) in small["parse_length"].as_object().ok_or("lengths")? {
        let actual = parse_length(Some(input));
        match (actual, expected.as_f64()) {
            (None, None) => {}
            (Some(left), Some(right)) => assert!((left - right).abs() < 1e-12, "length {input:?}"),
            _ => return Err(format!("length {input:?}: {actual:?} vs {expected}").into()),
        }
    }
    for (input, expected) in small["number"].as_object().ok_or("numbers")? {
        let value: f64 = input.parse()?;
        assert_eq!(
            number(value),
            expected.as_str().ok_or("text")?,
            "number {input}"
        );
    }
    for (input, expected) in small["recolor_style"].as_object().ok_or("styles")? {
        assert_eq!(
            recolor_style(input, "#abcdef"),
            expected.as_str().ok_or("text")?,
            "style {input:?}"
        );
    }
    for (input, expected) in small["strip_css"].as_object().ok_or("css")? {
        assert_eq!(
            strip_css(input),
            expected.as_str().ok_or("text")?,
            "css {input:?}"
        );
    }
    Ok(())
}

fn spec_number(value: &Value) -> Option<f64> {
    match value {
        Value::String(text) => text.parse().ok(),
        other => other.as_f64(),
    }
}

#[test]
fn style_limits_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let entries = root.join("entrees");
    let fixtures = read_json(&root.join("fixtures-xml.json"))?;
    let folder = entries.join("folder-Adwaita.svg");
    let heart = GlyphSource::Path(entries.join("glyph-phosphor.svg"));
    let mut failures = Vec::new();
    for (label, expected) in fixtures["styles"].as_object().ok_or("styles")? {
        let spec = &expected["spec"];
        let mut style = GlyphStyle::new("#241f31");
        if let Some(value) = spec_number(&spec["size"]) {
            style.size = value;
        }
        if let Some(value) = spec_number(&spec["offset_x"]) {
            style.offset_x = value;
        }
        if let Some(value) = spec_number(&spec["offset_y"]) {
            style.offset_y = value;
        }
        if let Some(value) = spec["color"].as_str() {
            style.color = value.to_owned();
        }
        if let Some(value) = spec["folder_tint"].as_str() {
            style.folder_tint = Some(value.to_owned());
        }
        if let Some(badge) = spec["badge"].as_object() {
            let mut built = Badge::new(GlyphSource::Path(entries.join("glyph-badge.svg")));
            if let Some(value) = badge.get("size").and_then(spec_number) {
                built.size = value;
            }
            if let Some(value) = badge.get("corner").and_then(Value::as_str) {
                built.corner = value.to_owned();
            }
            if let Some(value) = badge.get("color").and_then(Value::as_str) {
                built.color = value.to_owned();
            }
            style.badge = Some(built);
        }
        let glyph = if spec["none"].as_bool() == Some(true) {
            None
        } else {
            Some(&heart)
        };
        let actual = compose(&folder, glyph, &style).map(String::into_bytes);
        if let Some(problem) = outcome_matches(expected, actual) {
            failures.push(format!("{label}: {problem}"));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    Ok(())
}

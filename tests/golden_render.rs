mod support;

use std::error::Error;
use std::fs;
use std::path::Path;

use custicon::compose::{GlyphSource, GlyphStyle, compose};
use custicon::error::CusticonError;
use custicon::render::{
    auto_glyph_color, face_color, raster_from_bytes, raster_from_file, raster_from_svg,
};
use serde_json::Value;
use support::{TestResult, golden_dir, sha256_hex};

const DOCUMENT_SIZE: u16 = 48;
const UTF8_ALIASES: [&str; 2] = ["encoding=\"utf8\"", "encoding=\"utf_8\""];

fn read_json(path: &Path) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}

fn difference(expected: &Value, actual: Result<String, CusticonError>) -> Option<String> {
    let (key, value) = match &actual {
        Ok(text) => ("ok", text.as_str()),
        Err(error) => ("err", error.kind()),
    };
    (expected[key].as_str() != Some(value)).then(|| format!("expected {expected}, got {actual:?}"))
}

fn picture(data: &[u8]) -> Result<String, CusticonError> {
    raster_from_bytes(data, DOCUMENT_SIZE).map(|raster| sha256_hex(raster.data()))
}

fn decode_hex(text: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    (0..text.len())
        .step_by(2)
        .map(|start| {
            let pair = text.get(start..start + 2).ok_or("odd length")?;
            Ok(u8::from_str_radix(pair, 16)?)
        })
        .collect()
}

#[test]
fn every_reference_icon_is_identical_to_the_pixel() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let manifest = read_json(&root.join("manifeste.json"))?;
    let mut compared = 0;
    let mut failures = Vec::new();
    for case in manifest["cases"].as_array().ok_or("cases")? {
        let name = case["case"].as_str().ok_or("name")?;
        let svg = fs::read(root.join("reference").join(format!("{name}.svg")))?;
        for (key, expected) in case["pixels"].as_object().ok_or("pixels")? {
            let (size, scale) = key.split_once('@').ok_or("size")?;
            let pixels = size.parse::<u16>()? * scale.parse::<u16>()?;
            let raster = raster_from_svg(&svg, pixels)?;
            if expected.as_str() != Some(sha256_hex(raster.data()).as_str()) {
                failures.push(format!("{name} {key}"));
            }
            compared += 1;
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(compared, 1120);
    Ok(())
}

#[test]
fn theme_folders_and_their_automatic_colors_match_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let manifest = read_json(&root.join("manifeste.json"))?;
    for (theme, info) in manifest["folders"].as_object().ok_or("folders")? {
        let file = root
            .join("entrees")
            .join(info["file"].as_str().ok_or("file")?);
        for (size, expected) in info["direct"].as_object().ok_or("direct")? {
            let raster = raster_from_file(&file, size.parse()?)?;
            assert_eq!(
                Some(sha256_hex(raster.data()).as_str()),
                expected.as_str(),
                "{theme} {size}"
            );
        }
        let data = fs::read(&file)?;
        let color = auto_glyph_color(&data, "folder")?;
        assert_eq!(Some(color.as_str()), info["auto_color"].as_str(), "{theme}");
        let face = face_color(&data, "folder")?;
        for (index, channel) in [face.0, face.1, face.2].into_iter().enumerate() {
            let expected = info["face_color"][index].as_f64().ok_or("channel")?;
            assert!((channel - expected).abs() <= 1e-6, "{theme} {index}");
        }
    }
    Ok(())
}

#[test]
fn unusual_documents_render_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-rendu.json"))?;
    let mut failures = Vec::new();
    for (label, expected) in fixtures["documents"].as_object().ok_or("documents")? {
        let data = fs::read(root.join("entrees-rendu").join(format!("{label}.bin")))?;
        let automatic = auto_glyph_color(&data, "doc.svg");
        for (mode, actual) in [("image", picture(&data)), ("auto", automatic)] {
            if let Some(problem) = difference(&expected[mode], actual) {
                failures.push(format!("{label} {mode}: {problem}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn randomly_damaged_documents_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-rendu.json"))?;
    let adwaita = root.join("entrees/folder-Adwaita.svg");
    let heart = GlyphSource::Path(root.join("entrees/glyph-phosphor.svg"));
    let scratch = std::env::temp_dir().join(format!("custicon-damaged-{}.svg", std::process::id()));
    let plain = GlyphStyle::new("#241f31");
    let mut flat = GlyphStyle::new("#241f31");
    flat.folder_tint = Some("#33d17a".to_owned());
    flat.flat_tint = true;
    let mut failures = Vec::new();
    for entry in fixtures["aleatoires"].as_array().ok_or("random")? {
        let data = decode_hex(entry["data"].as_str().ok_or("data")?)?;
        fs::write(&scratch, &data)?;
        let hash = |svg: String| sha256_hex(svg.as_bytes());
        let outcomes = [
            ("image", picture(&data)),
            ("dossier", compose(&scratch, Some(&heart), &flat).map(hash)),
            (
                "glyphe",
                compose(&adwaita, Some(&GlyphSource::Bytes(data.clone())), &plain).map(hash),
            ),
        ];
        for (mode, actual) in outcomes {
            if let Some(problem) = difference(&entry[mode], actual) {
                let shown: String = String::from_utf8_lossy(&data).chars().take(400).collect();
                failures.push(format!("{mode}: {problem}\n    {shown:?}"));
            }
        }
    }
    fs::remove_file(&scratch)?;
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    Ok(())
}

#[test]
fn xml_declarations_and_encodings_behave_like_the_reference() -> TestResult {
    let Some(root) = golden_dir()? else {
        return Ok(());
    };
    let fixtures = read_json(&root.join("fixtures-rendu.json"))?;
    let adwaita = root.join("entrees/folder-Adwaita.svg");
    let style = GlyphStyle::new("#241f31");
    let mut failures = Vec::new();
    let mut accepted_beyond_reference = 0;
    for entry in fixtures["declarations"].as_array().ok_or("declarations")? {
        let data = decode_hex(entry["data"].as_str().ok_or("data")?)?;
        let shown = String::from_utf8_lossy(&data).into_owned();
        let accents_after_utf8_without_hyphen = std::str::from_utf8(&data)
            .is_ok_and(|text| !text.is_ascii() && UTF8_ALIASES.iter().any(|a| text.contains(a)))
            && data.contains(&0xe2);
        let actual = compose(&adwaita, Some(&GlyphSource::Bytes(data)), &style)
            .map(|svg| sha256_hex(svg.as_bytes()));
        if accents_after_utf8_without_hyphen {
            assert_eq!(entry["glyphe"]["err"].as_str(), Some("InvalidIconError"));
            assert!(actual.is_ok(), "{shown:?}");
            accepted_beyond_reference += 1;
        } else if let Some(problem) = difference(&entry["glyphe"], actual) {
            failures.push(format!("{problem}: {shown:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(accepted_beyond_reference, 4);
    Ok(())
}

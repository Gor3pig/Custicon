mod support;

use std::os::unix::fs::symlink;
use std::path::Path;

use custicon::folders::resolve;
use custicon::settings::{Settings, clean_appearance};
use serde_json::{Value, json};
use support::{Scratch, TestResult};

fn verdict(changes: Value) -> String {
    let mut values = json!({"glyph_name": "star"});
    if let (Some(values), Some(changes)) = (values.as_object_mut(), changes.as_object()) {
        values.extend(changes.clone());
    }
    let settings = values.as_object().map(Settings::from_stored);
    match settings.map(|settings| settings.and_then(|settings| settings.validate())) {
        Some(Err(error)) => {
            assert_eq!(error.kind(), "InvalidSettingsError");
            error.to_string()
        }
        _ => "accepted".to_owned(),
    }
}

#[test]
fn unusable_settings_are_refused_with_the_reason() {
    let source = "choose either a symbolic icon name, a file or a text";
    let numbers = "sizes and offsets must be finite numbers";
    let badge = "invalid text in the badge settings";
    let cases = [
        (json!({}), "accepted"),
        (json!({"unknown": [1]}), "accepted"),
        (json!({"glyph_name": null}), source),
        (json!({"glyph_name": ""}), source),
        (json!({"glyph_file": "/a"}), source),
        (json!({"glyph_text": "a"}), source),
        (json!({"glyph_name": null, "badge_glyph": "x"}), "accepted"),
        (json!({"glyph_name": null, "glyph_text": "abc"}), "accepted"),
        (
            json!({"glyph_name": null, "glyph_text": "abcd"}),
            "use at most 3 characters",
        ),
        (json!({"glyph_name": 3}), "invalid text in the settings"),
        (json!({"glyph_name": "a\0"}), "invalid text in the settings"),
        (json!({"tint": 1}), "invalid tint or accent setting"),
        (json!({"accent": null}), "invalid tint or accent setting"),
        (json!({"accent": true}), "accepted"),
        (
            json!({"accent": true, "color": "#ffffff"}),
            "choose either the system accent or a color",
        ),
        (json!({"color": "red"}), "invalid color 'red'"),
        (json!({"color": "#ABCdef"}), "accepted"),
        (json!({"folder_tint": "#fff"}), "invalid folder tint '#fff'"),
        (
            json!({"folder_tint_accent": "x"}),
            "invalid folder tint setting",
        ),
        (
            json!({"glyph_revision": true}),
            "invalid pictogram set revision",
        ),
        (
            json!({"glyph_revision": 1.5}),
            "invalid pictogram set revision",
        ),
        (
            json!({"glyph_copy": "../x.svg"}),
            "invalid stored pictogram",
        ),
        (json!({"size": "1"}), numbers),
        (json!({"offset_x": null}), numbers),
        (json!({"size": 0.2}), "accepted"),
        (json!({"size": 3}), "accepted"),
        (json!({"size": 3.01}), "size must be between 0.2 and 3.0"),
        (json!({"size": 0.19}), "size must be between 0.2 and 3.0"),
        (json!({"offset_x": -0.5, "offset_y": 0.5}), "accepted"),
        (
            json!({"offset_y": -0.51}),
            "offset must be between -0.5 and 0.5",
        ),
        (json!({"badge_glyph": ""}), badge),
        (json!({"badge_color": 1}), badge),
        (json!({"badge_color": "x"}), "invalid badge color 'x'"),
        (json!({"badge_corner": "up"}), "invalid badge corner 'up'"),
        (
            json!({"badge_size": "1"}),
            "the badge size must be a finite number",
        ),
        (
            json!({"badge_size": 0.51}),
            "the badge size must be between 0.15 and 0.5",
        ),
    ];
    for (changes, expected) in cases {
        assert_eq!(verdict(changes.clone()), expected, "{changes}");
    }
    for number in [f64::NAN, f64::INFINITY] {
        let settings = Settings {
            size: number,
            ..Settings::named("star")
        };
        assert!(
            settings
                .validate()
                .is_err_and(|error| error.to_string() == numbers)
        );
    }
}

#[test]
fn only_the_appearance_is_remembered() {
    let stored = json!({"glyph_name": "x", "size": 2, "color": "#ffffff", "glyph_revision": 3});
    let cleaned = stored.as_object().and_then(clean_appearance);
    assert_eq!(
        cleaned.map(Value::Object),
        Some(json!({"color": "#ffffff", "size": 2}))
    );
    let damaged = json!({"size": 9});
    assert_eq!(damaged.as_object().and_then(clean_appearance), None);
}

#[test]
fn unfinished_paths_are_resolved_without_looping() -> TestResult {
    let scratch = Scratch::new("folders")?;
    let root = std::fs::canonicalize(scratch.path())?;
    symlink("loop", root.join("loop"))?;
    symlink("absent/below", root.join("dangling"))?;
    let looping = resolve(&root.join("loop"), false)
        .err()
        .map(|e| e.to_string());
    assert_eq!(
        looping.as_deref(),
        Some("unusable folder path: too many symbolic links")
    );
    assert_eq!(
        resolve(&root.join("dangling/x/.."), false)?,
        root.join("absent/below")
    );
    assert_eq!(
        resolve(&root.join("dangling/"), true)?,
        root.join("dangling")
    );
    assert_eq!(
        resolve(Path::new("~"), false)?,
        std::fs::canonicalize(gio::glib::home_dir())?
    );
    Ok(())
}

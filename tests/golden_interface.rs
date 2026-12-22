mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use custicon::aboutinfo::{help_url, release_notes, website_url};
use custicon::error::CusticonError;
use custicon::i18n;
use custicon::preferences::WindowState;
use custicon::registry::{Backend, Entry};
use custicon::reports::{
    BackupSummary, Failures, RegenerationReport, ResetReport, RestoreReport, Status,
};
use custicon::ui::draft::{ColorMode, Draft};
use custicon::ui::palette::palette_colors;
use custicon::ui::{format, hsv, messages, windowstate};
use gtk::glib;
use serde_json::{Value, json};
use support::{TestResult, golden_dir};

type Failure = Box<dyn std::error::Error>;

const CHILD: &str = "CUSTICON_TEST_LANGUAGE";

fn fixtures() -> Result<Option<Value>, Failure> {
    let Some(root) = golden_dir()? else {
        return Ok(None);
    };
    let data = std::fs::read(root.join("fixtures-interface.json"))?;
    Ok(Some(serde_json::from_slice(&data)?))
}

fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
        }
        _ => left == right,
    }
}

fn check(
    lines: &Value,
    expected: impl Fn(&Value) -> Value,
    actual: impl Fn(&Value) -> Result<Value, Failure>,
) -> TestResult {
    let lines = lines.as_array().ok_or("not a list")?;
    assert!(!lines.is_empty());
    for line in lines {
        let (expected, actual) = (expected(line), actual(line)?);
        assert!(
            same(&actual, &expected),
            "for {line}\n  got      {actual}\n  expected {expected}"
        );
    }
    Ok(())
}

fn text(value: &Value) -> Result<&str, Failure> {
    Ok(value.as_str().ok_or("not a text")?)
}

fn number(value: &Value) -> Result<f64, Failure> {
    Ok(value.as_f64().ok_or("not a number")?)
}

fn count(value: &Value) -> Result<usize, Failure> {
    Ok(usize::try_from(value.as_u64().ok_or("not a count")?)?)
}

fn texts(value: &Value) -> Result<Vec<String>, Failure> {
    let items = value.as_array().ok_or("not a list")?;
    items
        .iter()
        .map(|item| Ok(text(item)?.to_owned()))
        .collect()
}

fn mode(mode: ColorMode, base: &str) -> &str {
    match mode {
        ColorMode::Base => base,
        ColorMode::Accent => "accent",
        ColorMode::Custom => "custom",
    }
}

fn plain(draft: &Draft) -> Value {
    json!({
        "folder": draft.folder.to_string_lossy(),
        "glyph_name": draft.glyph_name,
        "glyph_file": draft.glyph_file,
        "glyph_text": draft.glyph_text,
        "glyph_copy": draft.glyph_copy,
        "tint": draft.tint,
        "color_mode": mode(draft.color_mode, "auto"),
        "color": draft.color,
        "size": draft.size,
        "offset_x": draft.offset_x,
        "offset_y": draft.offset_y,
        "folder_tint_mode": mode(draft.folder_tint_mode, "none"),
        "folder_tint": draft.folder_tint,
        "badge_on": draft.badge_on,
        "badge_glyph": draft.badge_glyph,
        "badge_color": draft.badge_color,
        "badge_corner": draft.badge_corner,
        "badge_size": draft.badge_size,
    })
}

#[test]
fn drafts_follow_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    let expected = |line: &Value| {
        let mut line = line.clone();
        if let Some(applied) = line["applied"].as_object_mut()
            && applied["badge_glyph"].is_null()
        {
            applied.retain(|name, _| !name.starts_with("badge_"));
        }
        let names = ["draft", "styled", "flags", "applied", "look", "changed"];
        Value::Array(names.iter().map(|name| line[*name].take()).collect())
    };
    check(&fixtures["brouillons"], expected, |line| {
        let entry = Entry {
            folder: "/home/x/Été".to_owned(),
            digest: "d".to_owned(),
            theme: "Adwaita".to_owned(),
            color: text(&line["color"])?.to_owned(),
            settings: line["settings"].as_object().ok_or("no settings")?.clone(),
            previous: None,
            backend: Backend::Gvfs,
            directory_created: false,
        };
        let draft = Draft::from_entry(&entry);
        let styled = draft.with_appearance(line["appearance"].as_object().ok_or("no appearance")?);
        let changed = [
            draft.without_glyph(),
            draft.with_glyph_name("n"),
            draft.with_glyph_file("/f"),
            draft.with_glyph_text("t"),
            draft.with_glyph_text(""),
        ];
        Ok(json!([
            plain(&draft),
            plain(&styled),
            [
                draft.badge_active(),
                draft.has_glyph(),
                draft.is_ready(),
                draft.has_default_appearance(),
                styled.with_default_appearance().has_default_appearance()
            ],
            draft.to_settings().to_stored(),
            styled.appearance(),
            changed.iter().map(plain).collect::<Vec<_>>(),
        ]))
    })
}

#[test]
fn texts_and_links_follow_the_reference() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    let home = glib::home_dir().to_string_lossy().into_owned();
    let second = |line: &Value| line[1].clone();
    let both = |line: &Value| json!([line[1], line[2]]);
    let third = |line: &Value| line[2].clone();
    let fourth = |line: &Value| line[3].clone();
    check(&fixtures["chemins"], both, |line| {
        let path = PathBuf::from(format!("{home}{}", text(&line[0])?));
        let name = (!line[2].is_null()).then(|| format::folder_name(&path));
        let shown = format::display_path(&path).replace(&home, "HOME");
        Ok(json!([shown, name]))
    })?;
    check(&fixtures["chemins_absolus"], both, |line| {
        let path = Path::new(text(&line[0])?);
        Ok(json!([
            format::display_path(path),
            format::folder_name(path)
        ]))
    })?;
    check(&fixtures["portail"], second, |line| {
        Ok(json!(format::is_portal_path(Path::new(text(&line[0])?))))
    })?;
    check(&fixtures["saisies"], second, |line| {
        Ok(json!(format::parse_percent(text(&line[0])?)))
    })?;
    check(&fixtures["depuis"], second, |line| {
        Ok(json!(format::from_percent(number(&line[0])?)))
    })?;
    check(&fixtures["liens"], both, |line| {
        let languages = texts(&line[0])?;
        Ok(json!([help_url(&languages), website_url(&languages)]))
    })?;
    let metainfo = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/io.github.gor3pig.Custicon.metainfo.xml.in"),
    )?;
    check(&fixtures["notes"], third, |line| {
        let french = line[1].as_bool().ok_or("no language")?;
        Ok(json!(release_notes(&metainfo, text(&line[0])?, french)))
    })?;
    check(&fixtures["notes_essai"], fourth, |line| {
        let french = line[2].as_bool().ok_or("no language")?;
        let notes = release_notes(text(&line[0])?, text(&line[1])?, french);
        Ok(json!(notes))
    })?;
    check(&fixtures["teintes"], both, |line| {
        let color = hsv::hsv_of(text(&line[0])?);
        Ok(json!([[color.0, color.1, color.2], hsv::hex_of(color)]))
    })?;
    check(&fixtures["melanges"], second, |line| {
        let part = |index: usize| number(&line[0][index]);
        Ok(json!(hsv::hex_of((part(0)?, part(1)?, part(2)?))))
    })?;
    check(&fixtures["codes"], second, |line| {
        Ok(json!(hsv::normalized_hex(text(&line[0])?)))
    })?;
    check(&fixtures["fenetres"], third, |line| {
        let remembered = line[0].as_array().map(|values| WindowState {
            width: values[0].as_i64().unwrap_or_default(),
            height: values[1].as_i64().unwrap_or_default(),
            maximized: values[2] == true,
        });
        let side = |value: &Value| value.as_i64().and_then(|side| i32::try_from(side).ok());
        let screen = side(&line[1][0]).zip(side(&line[1][1]));
        let state = windowstate::initial_state(remembered, screen);
        Ok(json!([state.width, state.height, state.maximized]))
    })
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("/d{index}")).collect()
}

fn failures(count: usize) -> Failures {
    let mut failures = Failures::default();
    for name in names(count) {
        failures.record(name, "x");
    }
    failures
}

fn check_language(fixtures: &Value) -> TestResult {
    let second = |line: &Value| line[1].clone();
    let colors = palette_colors().map(|(_, name)| name);
    assert_eq!(json!(colors), fixtures["couleurs"]);
    check(
        &fixtures["pourcent"],
        |line| json!([line[1], line[2]]),
        |line| {
            let value = number(&line[0])?;
            Ok(json!([
                format::percent_text(value),
                format::number_text(value * 100.0)
            ]))
        },
    )?;
    check(&fixtures["erreurs"], second, |line| {
        let detail = "détail".to_owned();
        let error = match text(&line[0])? {
            "IconNotFoundError" => CusticonError::IconNotFound(detail),
            "InvalidIconError" => CusticonError::InvalidIcon(detail),
            "InvalidSettingsError" => CusticonError::InvalidSettings(detail),
            "FolderError" => CusticonError::Folder(detail),
            "MetadataError" => CusticonError::Metadata(detail),
            "StoreError" => CusticonError::Store(detail),
            "IconSetError" => CusticonError::IconSet(detail),
            other => return Err(other.into()),
        };
        Ok(json!(messages::describe_error(&error)))
    })?;
    check(
        &fixtures["etats"],
        |line| json!([line[1], line[2], line[3]]),
        |line| {
            let status = match text(&line[0])? {
                "ok" => Status::Ok,
                "folder-missing" => Status::FolderMissing,
                "icon-changed" => Status::IconChanged,
                "icon-file-missing" => Status::IconFileMissing,
                "unreadable" => Status::Unreadable,
                other => return Err(other.into()),
            };
            Ok(json!([
                messages::status_label(status),
                messages::status_banner(status),
                messages::banner_action(status)
            ]))
        },
    )?;
    check(&fixtures["retraits"], second, |line| {
        let counts = &line[0];
        Ok(json!(messages::reset_report_lines(&ResetReport {
            restored: names(count(&counts[0])?),
            kept: names(count(&counts[1])?),
            missing: names(count(&counts[2])?),
            failed: failures(count(&counts[3])?),
        })))
    })?;
    check(&fixtures["sauvegarde"], second, |line| {
        Ok(json!(messages::backup_summary_lines(&BackupSummary {
            folders: count(&line[0][0])?,
            styles: count(&line[0][1])?,
            pictograms: count(&line[0][2])?,
        })))
    })?;
    check(&fixtures["restaurations"], second, |line| {
        let counts = &line[0];
        Ok(json!(messages::restore_report_lines(&RestoreReport {
            restored: names(count(&counts[0])?),
            kept: names(count(&counts[1])?),
            missing: names(count(&counts[2])?),
            failed: failures(count(&counts[3])?),
            styles_added: count(&counts[4])?,
            styles_rejected: count(&counts[5])?,
        })))
    })?;
    check(&fixtures["regenerations"], second, |line| {
        let counts = &line[0];
        let of = |amount, status| names(amount).into_iter().map(move |name| (name, status));
        let changed = of(count(&counts[2])?, Status::IconChanged);
        let missing = of(count(&counts[3])?, Status::FolderMissing);
        Ok(json!(messages::report_lines(&RegenerationReport {
            updated: names(count(&counts[0])?),
            unchanged: names(count(&counts[1])?),
            skipped: changed.chain(missing).collect(),
            failed: failures(count(&counts[4])?),
        })))
    })
}

#[test]
fn messages_follow_the_reference_in_each_language() -> TestResult {
    let Some(fixtures) = fixtures()? else {
        return Ok(());
    };
    if let Some(language) = std::env::var_os(CHILD) {
        i18n::init()?;
        return check_language(&fixtures["langues"][language.to_str().ok_or("bad language")?]);
    }
    let locale = golden_dir()?.ok_or("no golden data")?.join("locale");
    for (language, locale_name) in [("en", "C.UTF-8"), ("fr", "fr_FR.UTF-8")] {
        let output = Command::new(std::env::current_exe()?)
            .args(["--exact", "messages_follow_the_reference_in_each_language"])
            .env(CHILD, language)
            .env("LC_ALL", locale_name)
            .env("LANGUAGE", if language == "fr" { "fr" } else { "" })
            .env("CUSTICON_LOCALEDIR", &locale)
            .output()?;
        assert!(
            output.status.success(),
            "{language}: {}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    Ok(())
}

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use custicon::VERSION;
use custicon::aboutinfo::{current_release_notes, help_url, release_notes, website_url};
use custicon::error::CusticonError;
use custicon::registry::{Backend, Entry};
use custicon::reports::{BackupSummary, RegenerationReport, ResetReport, RestoreReport, Status};
use custicon::ui::draft::{ColorMode, DEFAULT_COLOR, DEFAULT_FOLDER_TINT, Draft};
use custicon::ui::format::{
    display_path, folder_name, from_percent, is_portal_path, number_text, parse_percent,
    percent_text, to_percent,
};
use custicon::ui::messages::{
    backup_summary_lines, banner_action, describe_error, report_lines, reset_report_lines,
    restore_report_lines, status_banner, status_label,
};
use gtk::glib;
use serde_json::{Value, json};
use support::{Scratch, TestResult};

type Failure = Box<dyn Error>;

const NOTES: &str = "<component><releases><release version=\"1.3.0\"><description><p>Intro &amp; more \"a\".</p><p xml:lang=\"fr\">Début.</p><foo>Stray</foo><ul><li>First <code>x</code></li><li xml:lang=\"de\">Erste</li><li>Second</li><li xml:lang=\"fr\">Deux</li></ul></description></release><release version=\"1.2.0\"/></releases></component>";
const METAINFO: &str = "io.github.gor3pig.Custicon.metainfo.xml";

fn entry(settings: Value) -> Result<Entry, Failure> {
    Ok(Entry {
        folder: "/f".to_owned(),
        digest: "0".repeat(32),
        theme: "Adwaita".to_owned(),
        color: "#438de6".to_owned(),
        settings: settings.as_object().ok_or("object")?.clone(),
        previous: None,
        backend: Backend::Gvfs,
        directory_created: false,
    })
}

fn draft(settings: Value) -> Result<Draft, Failure> {
    Ok(Draft::from_entry(&entry(settings)?))
}

fn star() -> Draft {
    Draft::new("/f").with_glyph_name("star-symbolic")
}

#[test]
fn a_draft_has_one_pictogram_at_a_time() {
    let empty = Draft::new("/f");
    assert!(!empty.is_ready() && empty.has_default_appearance());
    assert_eq!(
        (empty.color_mode, empty.color.as_str()),
        (ColorMode::Base, DEFAULT_COLOR)
    );
    let sources = |draft: &Draft| {
        (
            draft.glyph_name.clone(),
            draft.glyph_file.clone(),
            draft.glyph_text.clone(),
        )
    };
    let text = |value: &str| Some(value.to_owned());
    for start in [
        star(),
        empty.with_glyph_file("/x.svg"),
        empty.with_glyph_text("Z"),
    ] {
        assert!(start.is_ready());
        assert_eq!(
            sources(&start.with_glyph_name("a")),
            (text("a"), None, None)
        );
        assert_eq!(
            sources(&start.with_glyph_file("/a.svg")),
            (None, text("/a.svg"), None)
        );
        assert_eq!(
            sources(&start.with_glyph_text("A")),
            (None, None, text("A"))
        );
        assert_eq!(sources(&start.with_glyph_text("")), (None, None, None));
        assert_eq!(sources(&start.without_glyph()), (None, None, None));
    }
    let badge = Draft {
        badge_on: true,
        badge_glyph: text("heart-symbolic"),
        ..star()
    };
    assert!(badge.without_glyph().is_ready() && !badge.without_glyph().has_glyph());
    assert_eq!(
        badge.without_glyph().to_settings().badge_glyph,
        text("heart-symbolic")
    );
    let off = Draft {
        badge_on: false,
        ..badge.clone()
    };
    assert!(!off.without_glyph().is_ready());
    assert_eq!(off.to_settings().badge_glyph, None);
    assert!(
        !Draft {
            badge_glyph: None,
            ..badge.clone()
        }
        .badge_active()
    );
    assert!(!badge.appearance().contains_key("badge_glyph"));
    assert!(badge.with_default_appearance().badge_active());
}

#[test]
fn a_draft_comes_back_from_its_folder() -> TestResult {
    let custom = Draft {
        color_mode: ColorMode::Custom,
        color: "#123456".to_owned(),
        size: 1.2,
        offset_x: 0.1,
        offset_y: -0.1,
        tint: false,
        folder_tint_mode: ColorMode::Custom,
        folder_tint: "#654321".to_owned(),
        badge_on: true,
        badge_glyph: Some("h".to_owned()),
        badge_corner: "tr".to_owned(),
        badge_color: "#3a944a".to_owned(),
        badge_size: 0.25,
        ..star()
    };
    let saved = Entry {
        settings: custom.to_settings().to_stored(),
        ..entry(json!({}))?
    };
    assert_eq!(Draft::from_entry(&saved), custom);
    let automatic = draft(json!({"glyph_name": "a"}))?;
    assert_eq!(
        (automatic.color_mode, automatic.color.as_str()),
        (ColorMode::Base, "#438de6")
    );
    assert_eq!(
        (automatic.badge_corner.as_str(), automatic.badge_size),
        ("br", 0.3)
    );
    let kept = draft(json!({"glyph_name": "mine-s:i", "glyph_copy": "copy.svg"}))?;
    assert_eq!(kept.to_settings().glyph_copy.as_deref(), Some("copy.svg"));
    assert_eq!(kept.with_glyph_name("a").to_settings().glyph_copy, None);
    assert_eq!(kept.with_glyph_text("A").to_settings().glyph_copy, None);
    let first = draft(json!({"glyph_name": "a", "glyph_file": "/x.svg", "glyph_text": "Z"}))?;
    assert_eq!((first.glyph_file, first.glyph_text), (None, None));
    Ok(())
}

#[test]
fn damaged_settings_fall_back_to_usable_values() -> TestResult {
    let damaged = draft(
        json!({"glyph_name": "a", "size": "big", "offset_x": null, "offset_y": true, "color": "red", "tint": "yes", "accent": "yes", "folder_tint": 5, "folder_tint_accent": "yes", "badge_glyph": "h", "badge_color": "green", "badge_corner": "middle", "badge_size": true}),
    )?;
    assert_eq!(
        (damaged.size, damaged.offset_x, damaged.offset_y),
        (1.0, 0.0, 0.0)
    );
    assert_eq!(
        (damaged.color_mode, damaged.color.as_str()),
        (ColorMode::Base, "#438de6")
    );
    assert_eq!(
        (damaged.folder_tint_mode, damaged.folder_tint.as_str()),
        (ColorMode::Base, DEFAULT_FOLDER_TINT)
    );
    assert_eq!(
        (
            damaged.badge_color.as_str(),
            damaged.badge_corner.as_str(),
            damaged.badge_size
        ),
        ("#e62d42", "br", 0.3)
    );
    assert!(damaged.tint && draft(json!({"tint": 0}))?.tint);
    let far = draft(json!({"size": 1e9, "offset_x": -50, "offset_y": 50, "badge_size": 9}))?;
    assert_eq!(
        (far.size, far.offset_x, far.offset_y, far.badge_size),
        (3.0, -0.5, 0.5, 0.5)
    );
    let near = draft(json!({"size": 0, "badge_size": 0.01}))?;
    assert_eq!((near.size, near.badge_size), (0.2, 0.15));
    for value in [json!(""), json!(3), json!(["a"]), json!("a\u{0}b")] {
        let found = draft(json!({"glyph_name": value, "glyph_text": value, "badge_glyph": value}))?;
        assert!(!found.is_ready(), "{value}");
    }
    Ok(())
}

#[test]
fn colors_follow_their_mode() -> TestResult {
    let modes = [
        (ColorMode::Base, None, false),
        (ColorMode::Accent, None, true),
        (ColorMode::Custom, Some("#112233"), false),
    ];
    for (mode, color, accent) in modes {
        let draft = Draft {
            color_mode: mode,
            color: "#112233".to_owned(),
            folder_tint_mode: mode,
            folder_tint: "#112233".to_owned(),
            ..star()
        };
        let settings = draft.to_settings();
        settings.validate()?;
        assert_eq!(
            (settings.color.as_deref(), settings.accent),
            (color, accent)
        );
        assert_eq!(
            (settings.folder_tint.as_deref(), settings.folder_tint_accent),
            (color, accent)
        );
        assert_eq!(draft.has_default_appearance(), mode == ColorMode::Base);
        let other = Draft {
            color_mode: ColorMode::Accent,
            folder_tint_mode: ColorMode::Accent,
            ..star()
        };
        let restored = other.with_appearance(&draft.appearance());
        assert_eq!(
            (restored.color_mode, restored.folder_tint_mode),
            (mode, mode)
        );
        assert_eq!(restored.color == "#112233", mode == ColorMode::Custom);
        assert_eq!(restored.with_appearance(&Default::default()), restored);
        assert!(restored.with_default_appearance().has_default_appearance());
        assert_eq!(restored.glyph_name, star().glyph_name);
    }
    for change in [
        Draft {
            size: 1.1,
            ..star()
        },
        Draft {
            offset_x: 0.01,
            ..star()
        },
        Draft {
            offset_y: -0.01,
            ..star()
        },
    ] {
        assert!(!change.has_default_appearance());
        assert_eq!(star().with_appearance(&change.appearance()), change);
    }
    let both = json!({"color": "#00ff00", "accent": true, "folder_tint": "#00ff00", "folder_tint_accent": true});
    let both = draft(both)?;
    assert_eq!(
        (both.color_mode, both.folder_tint_mode),
        (ColorMode::Custom, ColorMode::Accent)
    );
    assert_eq!(
        draft(json!({"accent": true}))?.color_mode,
        ColorMode::Accent
    );
    Ok(())
}

#[test]
fn paths_and_percentages_are_shown_simply() {
    let home = glib::home_dir();
    let sibling = PathBuf::from(format!("{}2/x", home.display()));
    assert_eq!(display_path(&home), "~");
    assert_eq!(display_path(&home.join("Documents/A")), "~/Documents/A");
    assert_eq!(display_path(&sibling), sibling.display().to_string());
    assert_eq!(display_path(Path::new("/srv/data")), "/srv/data");
    assert_eq!(folder_name(Path::new("/a/b/Projects")), "Projects");
    assert_eq!(folder_name(Path::new("/")), "/");
    for (path, wanted) in [
        ("/run/user/1000/doc/abcd/Projects", true),
        ("/home/someone/doc/Projects", false),
        ("/run/user/1000/gvfs/x", false),
        ("/run/media/someone/disk", false),
    ] {
        assert_eq!(is_portal_path(Path::new(path)), wanted, "{path}");
    }
    for (value, text) in [
        (1.0, "100%"),
        (-0.25, "-25%"),
        (0.0, "0%"),
        (0.125, "12.5%"),
        (1.005, "100.5%"),
        (-0.005, "-0.5%"),
    ] {
        assert_eq!(percent_text(value), text);
    }
    for (text, value) in [
        ("12", 12.0),
        ("-5", -5.0),
        ("12,5", 12.5),
        (" 12.5 % ", 12.5),
        ("12\u{a0}%", 12.0),
        ("7\u{202f}%", 7.0),
        ("-0,5", -0.5),
    ] {
        assert_eq!(parse_percent(text), Some(value), "{text}");
    }
    for text in [
        "", " ", "%", "abc", "12abc", "1,2,3", "nan", "inf", "-inf", "1e999", "--5",
    ] {
        assert_eq!(parse_percent(text), None, "{text}");
    }
    assert_eq!(
        (number_text(150.0), number_text(0.0)),
        ("150".to_owned(), "0".to_owned())
    );
    for value in [100.5, -37.5, 33.5] {
        assert_eq!(parse_percent(&number_text(value)), Some(value));
    }
    assert_eq!(to_percent(from_percent(33.5)), 33.5);
    assert_eq!(
        (from_percent(100.5), from_percent(33.333_333)),
        (1.005, 0.3333)
    );
}

#[test]
fn every_problem_is_explained() {
    let errors: [fn(String) -> CusticonError; 7] = [
        CusticonError::IconNotFound,
        CusticonError::InvalidIcon,
        CusticonError::InvalidSettings,
        CusticonError::Folder,
        CusticonError::Metadata,
        CusticonError::Store,
        CusticonError::IconSet,
    ];
    let mut summaries: Vec<String> = Vec::new();
    for error in errors {
        let text = describe_error(&error("the detail".to_owned()));
        let (summary, detail) = text.split_once("\n\n").unwrap_or_default();
        assert_eq!(detail, "the detail");
        assert!(!summary.is_empty() && !summaries.contains(&summary.to_owned()));
        summaries.push(summary.to_owned());
    }
    for status in [
        Status::FolderMissing,
        Status::IconChanged,
        Status::IconFileMissing,
        Status::Unreadable,
    ] {
        assert!(status_label(status).is_some() && status_banner(status).is_some());
        assert_eq!(
            banner_action(status).is_some(),
            status != Status::Unreadable
        );
    }
    assert_eq!(
        (
            status_label(Status::Ok),
            status_banner(Status::Ok),
            banner_action(Status::Ok)
        ),
        (None, None, None)
    );
    assert_eq!(
        banner_action(Status::FolderMissing).as_deref(),
        Some("Find the Folder…")
    );
}

#[test]
fn reports_count_every_outcome() {
    let list = |count: usize| vec!["x".to_owned(); count];
    let failures = |count: usize| {
        let mut failed = custicon::reports::Failures::default();
        (0..count).for_each(|number| failed.record(number.to_string(), "boom"));
        failed
    };
    let skipped = [
        Status::IconChanged,
        Status::FolderMissing,
        Status::FolderMissing,
    ];
    let regeneration = RegenerationReport {
        updated: list(1),
        unchanged: list(2),
        skipped: skipped.map(|status| ("x".to_owned(), status)).to_vec(),
        failed: failures(1),
    };
    assert_eq!(
        report_lines(&regeneration),
        [
            "1 icon updated",
            "2 icons already up to date",
            "1 folder skipped: icon changed outside Custicon",
            "2 folders not found",
            "1 folder could not be updated"
        ]
    );
    let reset = ResetReport {
        restored: list(2),
        kept: list(1),
        missing: list(1),
        failed: failures(3),
    };
    assert_eq!(
        reset_report_lines(&reset),
        [
            "2 icons removed",
            "1 icon kept because you changed it outside Custicon",
            "1 folder not found and forgotten",
            "3 icons could not be removed"
        ]
    );
    let restore = RestoreReport {
        restored: list(1),
        missing: list(1),
        kept: list(2),
        failed: failures(1),
        styles_added: 4,
        styles_rejected: 1,
    };
    assert_eq!(
        restore_report_lines(&restore),
        [
            "1 icon restored",
            "1 folder not found, ignored",
            "2 folders whose icon was changed elsewhere, left as they are",
            "1 icon could not be restored",
            "4 styles added",
            "1 style ignored because it is not valid"
        ]
    );
    assert!(
        report_lines(&Default::default()).is_empty()
            && reset_report_lines(&Default::default()).is_empty()
            && restore_report_lines(&Default::default()).is_empty()
    );
    let summary = BackupSummary {
        folders: 7,
        styles: 1,
        pictograms: 12,
    };
    assert_eq!(
        backup_summary_lines(&summary),
        [
            "7 customized folders",
            "1 named style",
            "12 recent or favorite pictograms"
        ]
    );
}

#[test]
fn release_notes_are_read_in_both_languages() -> TestResult {
    let notes = |french| release_notes(NOTES, "1.3.0", french);
    assert_eq!(
        notes(false).as_deref(),
        Some("<p>Intro &amp; more \"a\".</p><ul><li>First x</li><li>Second</li></ul>")
    );
    assert_eq!(
        notes(true).as_deref(),
        Some("<p>Début.</p><ul><li>First x</li><li>Deux</li></ul>")
    );
    for (text, version) in [
        (NOTES, "9.9.9"),
        (NOTES, "1.2.0"),
        ("<component><release", "1.3.0"),
        ("", "1.3.0"),
    ] {
        assert_eq!(release_notes(text, version, false), None);
    }
    let scratch = Scratch::new("metainfo")?;
    let place = |name: &str| scratch.path().join(name);
    for name in ["good", "damaged"] {
        fs::create_dir_all(place(name).join("metainfo"))?;
    }
    fs::write(place("good").join("metainfo").join(METAINFO), NOTES)?;
    fs::write(
        place("damaged").join("metainfo").join(METAINFO),
        b"\xff\xfe\x00",
    )?;
    let found = |names: &[&str], languages: &[&str]| {
        let places: Vec<PathBuf> = names.iter().map(|name| place(name)).collect();
        current_release_notes("1.3.0", languages, &places)
    };
    assert_eq!(found(&["empty", "good"], &["fr_FR", "fr"]), notes(true));
    assert_eq!(found(&["good", "damaged"], &["en_US", "fr"]), notes(false));
    assert_eq!(found(&["damaged", "good"], &["en"]), None);
    let nowhere: [PathBuf; 0] = [];
    for languages in [["en"], ["fr"]] {
        let shipped = current_release_notes(VERSION, &languages, &nowhere).ok_or("no notes")?;
        assert!(shipped.starts_with("<p>") && shipped.contains("<li>"));
    }
    Ok(())
}

#[test]
fn links_follow_the_language_of_the_desktop() {
    let cases: [(&[&str], bool); 9] = [
        (&["fr_FR.UTF-8", "fr_FR", "fr", "C"], true),
        (&["br_FR", "br", "fr_FR", "fr", "C"], true),
        (&["fr_CA.UTF-8@euro"], true),
        (&["fr@euro"], true),
        (&["en_US", "en", "fr", "C"], false),
        (&["de_DE.UTF-8", "de", "C"], false),
        (&["C", "fr"], false),
        (&["frp"], false),
        (&[], false),
    ];
    for (languages, french) in cases {
        let help = if french {
            "help/fr/README.md"
        } else {
            "help/en/README.md"
        };
        let site = if french { "Custicon/fr/" } else { "Custicon/" };
        assert!(help_url(languages).ends_with(help), "{languages:?}");
        assert!(website_url(languages).ends_with(site), "{languages:?}");
    }
}

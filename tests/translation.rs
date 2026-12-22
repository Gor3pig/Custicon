mod support;

use std::path::PathBuf;
use std::process::Command;

use custicon::i18n::{count_text, fill, gettext, init};
use custicon::ui::format::percent_text;
use support::{Scratch, TestResult};

const LANGUAGE: &str = "CUSTICON_TRANSLATION_WORKER";
const REQUIRED: &str = "CUSTICON_REQUIRE_TRANSLATION";
const FRENCH_LOCALE: &str = "fr_FR.UTF-8";

fn updated(count: usize) -> String {
    count_text("%d icon updated", "%d icons updated", count)
}

fn speaks(language: &str) -> TestResult {
    init()?;
    let texts = [gettext("Apply"), updated(0), updated(1), updated(3)];
    let wanted = if language.starts_with("fr") {
        [
            "Appliquer",
            "0 icône mise à jour",
            "1 icône mise à jour",
            "3 icônes mises à jour",
        ]
    } else {
        [
            "Apply",
            "0 icons updated",
            "1 icon updated",
            "3 icons updated",
        ]
    };
    assert_eq!(texts, wanted);
    if language == FRENCH_LOCALE {
        assert!(percent_text(0.125).starts_with("12,5"));
    }
    Ok(())
}

#[test]
fn the_interface_is_translated() -> TestResult {
    if let Ok(language) = std::env::var(LANGUAGE) {
        return speaks(&language);
    }
    let scratch = Scratch::new("translation")?;
    let folder = scratch.path().join("fr/LC_MESSAGES");
    std::fs::create_dir_all(&folder)?;
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("po/fr.po");
    let compiled = Command::new("msgfmt")
        .arg("--output-file")
        .arg(folder.join("custicon.mo"))
        .arg(source)
        .status()?;
    assert!(compiled.success());
    let installed = Command::new("locale").arg("-a").output()?.stdout;
    let installed = String::from_utf8_lossy(&installed);
    let has = |wanted: &str| installed.lines().any(|name| name == wanted);
    let candidates = [("fr_FR.utf8", FRENCH_LOCALE), ("en_US.utf8", "en_US.UTF-8")];
    let Some((_, usable)) = candidates.into_iter().find(|(name, _)| has(name)) else {
        assert!(
            std::env::var_os(REQUIRED).is_none(),
            "no language installed"
        );
        return Ok(());
    };
    let mut cases = vec![("fr", usable), ("de", usable)];
    if usable == FRENCH_LOCALE {
        cases.push((FRENCH_LOCALE, FRENCH_LOCALE));
    }
    for (language, locale) in cases {
        let output = Command::new(std::env::current_exe()?)
            .env(LANGUAGE, language)
            .env("LANGUAGE", language.split('_').next().unwrap_or_default())
            .env("LC_ALL", locale)
            .env("CUSTICON_LOCALEDIR", scratch.path())
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{language}: {text}");
    }
    Ok(())
}

#[test]
fn values_replace_their_marks_once() {
    let values = [("%(folder)s", "%d 100%"), ("%d", "3")];
    assert_eq!(
        fill("%d%% of %(folder)s: %s %", &values),
        "3% of %d 100%: %s %"
    );
    assert_eq!(fill("", &values), "");
}

mod support;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use custicon::error::CusticonError;
use custicon::iconsets::{IconSet, IconSets, Language, Rank};
use custicon::input::check_svg_bytes;
use custicon::keywords::{PHOSPHOR_KEYWORDS, THEME_KEYWORDS, english_fragments};
use custicon::render::raster_from_svg;
use custicon::suggestions::{folder_words, suggest};
use custicon::textglyph::{MAX_CHARACTERS, text_to_svg};
use custicon::textutil::normalize_text;
use serde_json::{Value, json};
use support::{Scratch, TestResult};

type Failure = Box<dyn Error>;

const EVERYTHING: usize = 10_000;
const KEYS: [&str; 3] = ["phosphor", "emoji", "brands"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon")
}

fn shipped() -> IconSets {
    IconSets::new(&root(), None)
}

fn set<'a>(sets: &'a IconSets, key: &str) -> Result<&'a IconSet, Failure> {
    Ok(sets.get(key).ok_or("no set")?)
}

fn short(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, short)| short)
}

fn small(folder: &Path, names: &[&str], index: Option<Value>) -> Result<IconSets, Failure> {
    for key in KEYS {
        let place = folder.join(key);
        let _ = fs::remove_dir_all(&place);
        fs::create_dir_all(&place)?;
        for name in names {
            fs::write(place.join(format!("{name}.svg")), "<svg/>")?;
        }
        if let Some(index) = &index {
            let text = index.as_str().map_or(index.to_string(), str::to_owned);
            fs::write(place.join("index.json"), text)?;
        }
    }
    Ok(IconSets::new(folder, None))
}

#[test]
fn the_shipped_sets_are_complete_and_usable() -> TestResult {
    let sets = shipped();
    for (key, prefix, at_least) in [
        ("phosphor", "phosphor:", 1512),
        ("emoji", "emoji:", 1595),
        ("brands", "brand:", 3400),
    ] {
        let set = set(&sets, key)?;
        let names = set.all_names();
        assert!(names.len() >= at_least, "{key}");
        assert!(names.is_sorted_by(|left, right| left < right), "{key}");
        assert!(set.categories().is_sorted() && set.revision() >= 1);
        for name in &names {
            assert!(name.starts_with(prefix), "{name}");
            let allowed = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '-' | '_');
            assert!(short(name).chars().all(allowed), "{name}");
            check_svg_bytes(&fs::read(set.file(name)?)?)?;
        }
        let files = fs::read_dir(root().join(key))?.flatten();
        let drawn = files.filter(|file| file.path().extension().is_some_and(|end| end == "svg"));
        assert_eq!(drawn.count(), names.len(), "{key}");
    }
    for (key, file, text) in [
        ("phosphor", "LICENSE", "MIT License"),
        ("emoji", "LICENSE", "MIT"),
        ("emoji", "LICENSE-CLDR", "Unicode"),
        ("brands", "LICENSE", "CC0"),
        ("brands", "DISCLAIMER", ""),
    ] {
        let license = fs::read_to_string(root().join(key).join(file))?;
        assert!(
            !license.trim().is_empty() && license.contains(text),
            "{key}/{file}"
        );
    }
    for (key, source) in [
        ("phosphor", "phosphor-icons/core@"),
        ("emoji", "fluentui-emoji@"),
        ("emoji", "unicode-org/cldr@"),
        ("brands", "simple-icons/simple-icons@"),
    ] {
        assert!(set(&sets, key)?.source().contains(source), "{source}");
    }
    Ok(())
}

#[test]
fn a_name_belongs_to_the_set_of_its_prefix() -> TestResult {
    let sets = shipped();
    for (name, key) in [
        ("phosphor:house", "phosphor"),
        ("emoji:cat-face", "emoji"),
        ("brand:github", "brands"),
    ] {
        assert_eq!(sets.for_name(name).map(IconSet::key), Some(key));
        assert!(set(&sets, key)?.file(name)?.is_file());
    }
    for name in ["camera-symbolic", "", "unknown:thing", "Emoji:cat", "emoji"] {
        assert!(sets.for_name(name).is_none(), "{name}");
    }
    assert!(sets.get("nothing").is_none());
    let refused = [
        ("brands", "emoji:cat-face"),
        ("emoji", "brand:github"),
        ("emoji", "emoji:nothing-here"),
        ("emoji", "emoji:../cat-face"),
        ("phosphor", "phosphor:"),
        ("phosphor", "acorn"),
        ("phosphor", "phosphor:a/b"),
    ];
    for (key, name) in refused {
        let found = set(&sets, key)?.file(name);
        assert!(
            matches!(found, Err(CusticonError::IconNotFound(_))),
            "{name}: {found:?}"
        );
    }
    let phosphor = set(&sets, "phosphor")?;
    assert_eq!(
        phosphor.file("phosphor:phone-handset")?,
        phosphor.file("phosphor:phone")?
    );
    assert!(
        !phosphor
            .all_names()
            .contains(&"phosphor:phone-handset".to_owned())
    );
    let names = [
        ("phosphor:camera", "camera (Phosphor)", "camera (Phosphor)"),
        (
            "emoji:2nd-place-medal",
            "2nd place medal (Emoji)",
            "médaille d’argent (Émoji)",
        ),
        ("brand:github", "GitHub (Brand)", "GitHub (Marque)"),
        ("camera-symbolic", "camera-symbolic", "camera-symbolic"),
        ("unknown:thing", "unknown:thing", "unknown:thing"),
        ("emoji:not-there", "not there (Emoji)", "not there (Émoji)"),
    ];
    for (name, english, french) in names {
        assert_eq!(sets.display_name(name, Language::English), english);
        assert_eq!(sets.display_name(name, Language::French), french);
    }
    Ok(())
}

#[test]
fn searches_rank_names_before_words_and_words_before_parts() -> TestResult {
    let sets = shipped();
    let search = |key: &str, query: &str, limit: usize| sets.search(key, query, limit, Rank::Tag);
    for (key, query, first) in [
        ("phosphor", "house", "phosphor:house"),
        ("phosphor", "camera", "phosphor:camera"),
        ("emoji", "rocket", "emoji:rocket"),
        ("brands", "DOCKER", "brand:docker"),
        ("brands", "github", "brand:github"),
        ("brands", "dotenv", "brand:dotenv"),
    ] {
        assert_eq!(
            search(key, query, 12).first().map(String::as_str),
            Some(first),
            "{query}"
        );
    }
    for (key, query, wanted) in [
        ("phosphor", "telephone", "phosphor:phone"),
        ("emoji", "cat", "emoji:cat-face"),
        ("emoji", "medaille", "emoji:1st-place-medal"),
        ("brands", "git", "brand:gitlab"),
    ] {
        assert!(
            search(key, query, 100).contains(&wanted.to_owned()),
            "{query}"
        );
    }
    let house = search("phosphor", "house", EVERYTHING);
    let starting = house
        .iter()
        .take_while(|name| short(name).starts_with("house"));
    let starting: Vec<_> = starting.collect();
    assert!(starting.len() > 2 && starting.is_sorted());
    assert!(
        !house[starting.len()..]
            .iter()
            .any(|name| short(name).starts_with("house"))
    );
    assert_eq!(search("phosphor", "house", 3), house[..3]);
    assert_eq!(search("phosphor", "  HOUSE ", EVERYTHING), house);
    assert_eq!(
        search("emoji", "MÉDAILLE", 50),
        search("emoji", "medaille", 50)
    );
    let up = search("phosphor", "up", EVERYTHING);
    let first = up
        .iter()
        .take_while(|name| short(name).starts_with("up"))
        .count();
    assert!(first > 0 && up[first..].iter().any(|name| *name < up[0]));
    let all = set(&sets, "phosphor")?.all_names();
    assert_eq!(search("phosphor", "", EVERYTHING), all);
    assert_eq!(search("phosphor", "", 10), all[..10]);
    assert_eq!(
        search("phosphor", "phosphor", 10),
        ["phosphor:phosphor-logo"]
    );
    assert!(search("phosphor", "phosphor:house", 10).is_empty());
    assert!(
        search("emoji", "zz", 100)
            .iter()
            .all(|name| short(name).contains("zz"))
    );
    assert_eq!(
        sets.search("emoji", "cat", EVERYTHING, Rank::Exact),
        ["emoji:cat"]
    );
    let names = sets.search("emoji", "cat", EVERYTHING, Rank::Inside);
    let words = sets.search("emoji", "cat", EVERYTHING, Rank::Word);
    let everything = search("emoji", "cat", EVERYTHING);
    assert!(names.len() <= words.len() && words.len() < everything.len());
    assert_eq!(everything[..words.len()], words);
    let chat = search("emoji", "chat", 200);
    let last_cat = chat
        .iter()
        .rposition(|name| name.contains("cat"))
        .ok_or("no cat")?;
    let castle = chat
        .iter()
        .position(|name| name.contains("castle"))
        .ok_or("no castle")?;
    assert!(last_cat < castle);
    Ok(())
}

#[test]
fn categories_and_tags_describe_the_icons() -> TestResult {
    let sets = shipped();
    let phosphor = set(&sets, "phosphor")?;
    for wanted in ["nature", "development", "games", "weather"] {
        assert!(
            phosphor.categories().contains(&wanted.to_owned()),
            "{wanted}"
        );
    }
    let nature = phosphor.names_in_category("nature");
    assert!(nature.contains(&"phosphor:tree".to_owned()) && nature.is_sorted());
    assert!(phosphor.names_in_category("no-such-category").is_empty());
    assert!(
        phosphor
            .tags("phosphor:house")
            .contains(&"buildings".to_owned())
    );
    assert!(phosphor.tags("phosphor:nothing-here").is_empty());
    let emoji = set(&sets, "emoji")?;
    for wanted in [
        "smileys",
        "people",
        "nature",
        "food",
        "travel",
        "activities",
        "objects",
        "symbols",
        "flags",
    ] {
        assert!(emoji.names_in_category(wanted).len() >= 5, "{wanted}");
    }
    assert!(set(&sets, "brands")?.categories().is_empty());
    Ok(())
}

#[test]
fn a_damaged_index_never_hides_the_icons() -> TestResult {
    let scratch = Scratch::new("catalog-index")?;
    let names = |sets: &IconSets| -> Result<(Vec<String>, i64), Failure> {
        let set = set(sets, "phosphor")?;
        Ok((set.all_names(), set.revision()))
    };
    let both = || vec!["phosphor:a".to_owned(), "phosphor:b".to_owned()];
    let ignored = [
        None,
        Some(json!("{not json")),
        Some(json!([1, 2])),
        Some(json!({"revision": 2, "icons": []})),
        Some(json!({"revision": "2", "icons": {"a": {}}})),
        Some(json!({"revision": true, "icons": {"a": {}}})),
        Some(json!({"icons": {"a": {}}})),
    ];
    for index in ignored {
        let shown = format!("{index:?}");
        assert_eq!(
            names(&small(scratch.path(), &["b", "a"], index)?)?,
            (both(), 1),
            "{shown}"
        );
    }
    let index = json!({"revision": 2, "icons": {"b": {}, "a": {}, "ghost": {}, "c": "text"}});
    let sets = small(scratch.path(), &["a", "b", "c", "extra"], Some(index))?;
    assert_eq!(names(&sets)?, (both(), 2));
    assert!(set(&sets, "phosphor")?.file("phosphor:ghost").is_err());
    let sets = small(scratch.path(), &["big--cat_", "-caterpillar"], None)?;
    let found = |query: &str, worst| sets.search("phosphor", query, 10, worst);
    assert_eq!(
        found("cat", Rank::Tag),
        ["phosphor:-caterpillar", "phosphor:big--cat_"]
    );
    let index = json!({"revision": 2, "icons": {"alpha": {"t": ["catalog entry"]}, "beta": {"t": ["a cat here"]}}});
    let sets = small(scratch.path(), &["alpha", "beta"], Some(index))?;
    assert_eq!(
        sets.search("phosphor", "cat", 10, Rank::Tag),
        ["phosphor:beta", "phosphor:alpha"]
    );
    Ok(())
}

#[test]
fn french_words_lead_to_english_names() -> TestResult {
    let sets = shipped();
    let every = set(&sets, "phosphor")?.all_names();
    for (table, checked) in [(THEME_KEYWORDS, false), (PHOSPHOR_KEYWORDS, true)] {
        for (word, fragments) in table {
            assert_eq!(*word, normalize_text(word));
            assert!(word.chars().count() >= 2 && !fragments.is_empty(), "{word}");
            for (index, fragment) in fragments.iter().enumerate() {
                assert!(!fragments[..index].contains(fragment), "{word}: {fragment}");
                let known = every.iter().any(|name| short(name).contains(fragment));
                assert!(known || !checked, "{word}: {fragment}");
            }
        }
    }
    let theme = |query: &str| english_fragments(query, THEME_KEYWORDS);
    assert_eq!(theme("musique"), ["audio", "folder-music", "multimedia"]);
    assert_eq!(theme("ÉTOILE"), theme("  etoile "));
    assert!(theme("eto").contains(&"starred"));
    assert_eq!(theme("mot de pa"), ["dialog-password"]);
    assert_eq!(theme("telecharge"), ["folder-download"]);
    for nothing in ["", "m", "zzzz", "sique", "camera-photo"] {
        assert!(theme(nothing).is_empty(), "{nothing}");
    }
    assert_eq!(
        english_fragments("maison", PHOSPHOR_KEYWORDS),
        ["house", "garage", "couch"]
    );
    for (text, folded) in [
        ("Éléphant", "elephant"),
        ("Straße", "strasse"),
        ("Projects/2024", "projects/2024"),
    ] {
        assert_eq!(normalize_text(text), folded);
    }
    Ok(())
}

#[test]
fn a_folder_name_suggests_pictograms() -> TestResult {
    let words = [
        ("Mes Photos de vacances", vec!["mes", "photos", "vacances"]),
        ("Musique_2024-été", vec!["musique", "ete"]),
        ("ÉCOLE", vec!["ecole"]),
        ("Un de la 2024 ab", vec![]),
        ("MyPhotoAlbum", vec!["photo", "album"]),
        ("fooBarBaz", vec!["foo", "bar", "baz"]),
        ("photos Photos PHOTOS", vec!["photos"]),
        ("---", vec![]),
        ("", vec![]),
    ];
    for (name, wanted) in words {
        assert_eq!(folder_words(name), wanted, "{name}");
    }
    let sets = shipped();
    let names = |folder: &str| suggest(folder, &sets, 8);
    for (folder, wanted) in [
        ("Photos", "phosphor:camera"),
        ("Musique", "phosphor:music-notes"),
        ("Vacances", "phosphor:suitcase"),
        ("rocket", "phosphor:rocket"),
        ("Voitures", "phosphor:car"),
        ("Jeux", "phosphor:game-controller"),
        ("Docker", "brand:docker"),
        ("Photos Musique Voyage Docker", "brand:docker"),
        ("Photos vacances", "phosphor:suitcase"),
    ] {
        let found = names(folder);
        assert!(found.contains(&wanted.to_owned()), "{folder}: {found:?}");
        assert_eq!(found, names(folder));
        for name in &found {
            assert!(sets.for_name(name).ok_or("no set")?.file(name)?.is_file());
        }
    }
    assert!(!names("Dock").contains(&"brand:docker".to_owned()));
    assert!(!sets.search("emoji", "abai", 5, Rank::Tag).is_empty());
    assert!(names("abai").is_empty());
    assert!(names("chat").iter().any(|name| name.starts_with("emoji:")));
    assert!(names("Photos")[0].starts_with("phosphor:"));
    assert_eq!(
        suggest("Musique Photos", &sets, 2)[0],
        "phosphor:music-notes"
    );
    for nothing in ["xqzvw", "", "12 34"] {
        assert!(names(nothing).is_empty(), "{nothing}");
    }
    for limit in [1, 3, 8] {
        let mut found = suggest("Photos de voyage en voiture camera photo", &sets, limit);
        assert!(found.len() <= limit);
        let count = found.len();
        found.sort();
        found.dedup();
        assert_eq!(found.len(), count);
    }
    Ok(())
}

#[test]
fn letters_become_a_visible_shape() -> TestResult {
    let svg = text_to_svg("O")?;
    let raster = raster_from_svg(svg.as_bytes(), 64)?;
    let visible = (0..64 * 64).filter(|index| raster.pixel(index % 64, index / 64).3 > 0.8);
    let visible: Vec<(usize, usize)> = visible.map(|index| (index % 64, index / 64)).collect();
    assert!(visible.len() > 200);
    let rows = || visible.iter().map(|(_, row)| *row);
    let columns = || visible.iter().map(|(column, _)| *column);
    let margins = [
        rows().min(),
        rows().max().map(|last| 63 - last),
        columns().min(),
        columns().max().map(|last| 63 - last),
    ];
    assert!(
        margins
            .iter()
            .all(|margin| margin.is_some_and(|margin| margin < 8)),
        "{margins:?}"
    );
    assert_eq!(svg.matches("<path").count(), 1);
    assert_eq!(text_to_svg("  Z ")?, text_to_svg("Z")?);
    assert_ne!(text_to_svg("A")?, text_to_svg("B")?);
    assert!(text_to_svg(&"é".repeat(MAX_CHARACTERS)).is_ok());
    for text in ["", "   ", "\n", "\u{200b}", &"a".repeat(MAX_CHARACTERS + 1)] {
        let result = text_to_svg(text);
        assert!(
            matches!(result, Err(CusticonError::InvalidIcon(_))),
            "{text:?}"
        );
    }
    Ok(())
}

mod support;

use std::path::{Path, PathBuf};

use custicon::backup;
use custicon::customsets::{clean_name, slugify};
use custicon::error::CusticonError;
use custicon::iconsets::{IconSets, Language, Rank};
use custicon::keywords::{PHOSPHOR_KEYWORDS, THEME_KEYWORDS, english_fragments};
use custicon::suggestions::{DEFAULT_COUNT, folder_words, suggest};
use custicon::textglyph::text_to_svg;
use custicon::textutil::{is_invisible, is_word_letter, normalize_text};
use serde_json::{Value, json};
use support::{TestResult, decode_hex, golden_dir};

type Failure = Box<dyn std::error::Error>;

const RANKS: [Rank; 5] = [
    Rank::Exact,
    Rank::Prefix,
    Rank::Inside,
    Rank::Word,
    Rank::Tag,
];

fn fixtures(name: &str) -> Result<Option<Value>, Failure> {
    let Some(root) = golden_dir()? else {
        return Ok(None);
    };
    let data = std::fs::read(root.join("fixtures-briques.json"))?;
    let mut fixtures: Value = serde_json::from_slice(&data)?;
    Ok(Some(fixtures[name].take()))
}

fn sets() -> IconSets {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon");
    IconSets::new(&root, None)
}

fn outcome<T: Into<Value>>(result: Result<T, CusticonError>) -> Value {
    match result {
        Ok(value) => json!({"ok": value.into()}),
        Err(error) => json!({"err": error.to_string()}),
    }
}

fn text(value: &Value) -> Result<&str, Failure> {
    Ok(value.as_str().ok_or("not a text")?)
}

fn check(name: &str, actual: impl Fn(&Value) -> Result<Value, Failure>) -> TestResult {
    let Some(lines) = fixtures(name)? else {
        return Ok(());
    };
    let lines = lines.as_array().ok_or("not a list")?;
    assert!(!lines.is_empty());
    let mut failures = Vec::new();
    for line in lines {
        let actual = actual(line)?;
        let expected = line
            .as_array()
            .and_then(|line| line.last())
            .ok_or("empty")?;
        if &actual != expected {
            failures.push(format!("{}\n  {expected}\n  {actual}", line[0]));
        }
    }
    let count = failures.len();
    failures.truncate(20);
    assert!(count == 0, "{count} differences\n{}", failures.join("\n"));
    Ok(())
}

#[test]
fn every_character_is_folded_like_the_reference() -> TestResult {
    let Some(folded) = fixtures("normalises")? else {
        return Ok(());
    };
    let folded = folded.as_object().ok_or("normalises")?;
    let differences: Vec<String> = folded
        .iter()
        .filter(|(character, expected)| {
            normalize_text(character) != expected.as_str().unwrap_or("")
        })
        .map(|(character, expected)| {
            format!("{character:?} {expected} {:?}", normalize_text(character))
        })
        .collect();
    assert!(
        differences.is_empty(),
        "{}\n{}",
        differences.len(),
        differences.join("\n")
    );
    Ok(())
}

#[test]
fn characters_are_classified_like_the_reference() -> TestResult {
    let Some(ranges) = fixtures("lettres")? else {
        return Ok(());
    };
    let mut expected = std::collections::BTreeSet::new();
    for range in ranges.as_array().ok_or("lettres")? {
        let [first, last] = [0, 1].map(|i| range[i].as_u64().unwrap_or(0));
        expected.extend(first..=last);
    }
    let code = |character: char| u64::from(u32::from(character));
    let actual: std::collections::BTreeSet<u64> = ('\0'..=char::MAX)
        .filter(|character| is_word_letter(*character))
        .map(code)
        .collect();
    let unassigned = fixtures("non_attribues")?.ok_or("fixtures")?;
    let unassigned: std::collections::HashSet<u64> = unassigned
        .as_array()
        .ok_or("list")?
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let differences: Vec<&u64> = expected
        .symmetric_difference(&actual)
        .filter(|character| !unassigned.contains(character))
        .collect();
    assert!(differences.is_empty(), "{differences:x?}");
    for value in fixtures("invisibles")?
        .ok_or("fixtures")?
        .as_array()
        .ok_or("list")?
    {
        let character = value
            .as_u64()
            .and_then(|c| char::from_u32(u32::try_from(c).ok()?));
        assert!(character.is_some_and(is_invisible), "{value}");
    }
    Ok(())
}

#[test]
fn the_shipped_sets_are_read_like_the_reference() -> TestResult {
    let Some(expected) = fixtures("jeux")? else {
        return Ok(());
    };
    let sets = sets();
    for (key, expected) in expected.as_object().ok_or("jeux")? {
        let set = sets.get(key).ok_or("set")?;
        let names = set.all_names();
        let tags: Vec<&[String]> = names.iter().map(|name| set.tags(name)).collect();
        let display: Vec<[String; 2]> = names
            .iter()
            .map(|n| [Language::English, Language::French].map(|l| sets.display_name(n, l)))
            .collect();
        let categories: serde_json::Map<String, Value> = set
            .categories()
            .into_iter()
            .map(|category| (category.clone(), json!(set.names_in_category(&category))))
            .collect();
        let actual = json!({
            "names": names, "revision": set.revision(), "source": set.source(),
            "categories": categories, "tags": tags, "display": display,
        });
        for (part, value) in expected.as_object().ok_or("set")? {
            assert!(&actual[part] == value, "{key} {part}");
        }
        assert!(!set.is_user());
    }
    Ok(())
}

#[test]
fn searches_give_the_reference_results() -> TestResult {
    let sets = sets();
    check("recherches", |line| {
        let rank = line[2]
            .as_u64()
            .and_then(|rank| RANKS.get(usize::try_from(rank).ok()?));
        let limit = usize::try_from(line[3].as_u64().ok_or("limit")?)?;
        let rank = *rank.ok_or("rank")?;
        Ok(json!(sets.search(
            text(&line[0])?,
            text(&line[1])?,
            limit,
            rank
        )))
    })
}

#[test]
fn suggestions_match_the_reference() -> TestResult {
    let sets = sets();
    check("suggestions", |line| {
        let folder = text(&line[0])?;
        assert_eq!(json!(folder_words(folder)), line[1], "{folder}");
        Ok(json!(suggest(folder, &sets, DEFAULT_COUNT)))
    })
}

#[test]
fn keywords_match_the_reference() -> TestResult {
    let position = std::cell::Cell::new(0);
    check("fragments", |line| {
        let table = [THEME_KEYWORDS, PHOSPHOR_KEYWORDS][position.replace(position.get() + 1) % 2];
        Ok(json!(english_fragments(text(&line[0])?, table)))
    })
}

#[test]
fn small_conversions_match_the_reference() -> TestResult {
    let sets = sets();
    check("textes", |line| Ok(outcome(text_to_svg(text(&line[0])?))))?;
    check("slugs", |line| {
        let limit = usize::try_from(line[1].as_u64().ok_or("limit")?)?;
        Ok(json!(slugify(text(&line[0])?, limit)))
    })?;
    check("noms", |line| Ok(outcome(clean_name(text(&line[0])?))))?;
    check("fichiers", |line| {
        let name = text(&line[0])?;
        let key = match name {
            "phosphor:phone-handset" | "phosphor:heart" | "emoji:heart" => "phosphor",
            "brand:" => "brands",
            _ => "emoji",
        };
        let file = sets.get(key).ok_or("set")?.file(name);
        let name = |path: PathBuf| {
            path.file_name()
                .and_then(|n| Path::new(n).to_str())
                .unwrap_or("")
                .to_owned()
        };
        Ok(outcome(file.map(name)))
    })?;
    check("sauvegardes", |line| {
        let parsed = backup::parse(&decode_hex(text(&line[0])?)?);
        Ok(outcome(parsed.map(|document| {
            json!(backup::folder_items(&document).collect::<Vec<_>>())
        })))
    })
}

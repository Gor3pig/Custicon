use std::fs;
use std::path::PathBuf;

use custicon_tools::download::safe_place;
use custicon_tools::icon_sets::{
    BRANDS, EMOJI, EXCLUDED_BRANDS, Files, PHOSPHOR, SOURCES, Source, build_brands, build_emoji,
    build_phosphor, content_digest, sha256_hex, slugify, write_set,
};
use custicon_tools::{Outcome, cargo_sources, project};
use regex::Regex;
use serde_json::{Value, json};

type TestResult = Outcome<()>;

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
const ICONS: &str = "export const icons = (<const>[
  {
    name: \"acorn\",
    pascal_name: \"Acorn\",
    categories: [IconCategory.FINANCE, IconCategory.NATURE],
    figma_category: FigmaCategory.WEATHER,
    tags: [
      \"*new*\",
      \"savings\",
      \"nut\",
    ],
    codepoint: 60314,
  },
  {
    name: \"ghost\",
    categories: [IconCategory.GAMES],
    tags: [],
    codepoint: 1,
  },
]);";
const FRENCH: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>
<!DOCTYPE ldml SYSTEM \"../../common/dtd/ldml.dtd\">
<!-- Copyright © 1991-2025 Unicode, Inc. -->
<ldml><annotations>
<annotation cp=\"😀\">visage | Sourire | visage</annotation>
<annotation cp=\"😀\" type=\"tts\">visage rieur</annotation>
<annotation cp=\"❤\u{200d}🔥\" type=\"tts\">cœur en feu</annotation>
</annotations></ldml>";
const UNICODE: &str = "Something else\nAll other content in this repo is released under UNICODE LICENSE V3\n\nText.\n\n";

fn files(items: &[(&str, &str)]) -> Files {
    let owned = |(path, data): &(&str, &str)| ((*path).to_owned(), data.as_bytes().to_vec());
    items.iter().map(owned).collect()
}

fn without(files: &Files, path: &str) -> Files {
    let mut files = files.clone();
    files.remove(path);
    files
}

fn phosphor() -> Files {
    files(&[
        ("assets/regular/acorn.svg", SVG),
        ("assets/regular/unknown.svg", SVG),
        ("src/icons.ts", ICONS),
        ("LICENSE", "MIT License\n"),
    ])
}

fn emoji(items: &[(&str, &str, &str, &str)]) -> Files {
    let mut found = files(&[
        ("LICENSE", "MIT License\n"),
        ("extra:LICENSE", UNICODE),
        ("extra:common/annotations/fr.xml", FRENCH),
    ]);
    for (folder, glyph, group, place) in items {
        let metadata = json!({"cldr": folder.to_lowercase(), "glyph": glyph, "group": group, "keywords": ["Face", "grin"]});
        let place = format!("assets/{folder}/{place}");
        found.insert(place.clone(), place.into_bytes());
        let name = format!("assets/{folder}/metadata.json");
        found.insert(name, metadata.to_string().into_bytes());
    }
    found
}

fn brands() -> Files {
    let data = json!([{"title": "Dot & Env", "aliases": {"aka": ["DotEnv"], "loc": {"fr-FR": "Point env"}, "dup": [{"title": "Twin"}]}}, {"title": "GitHub"}]);
    files(&[
        (
            "icons/dotenv.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Dot &amp; Env</title></svg>",
        ),
        ("icons/untitled.svg", SVG),
        ("data/simple-icons.json", &data.to_string()),
        ("LICENSE.md", "CC0\n"),
        ("DISCLAIMER.md", "Trademarks\n"),
    ])
}

#[test]
fn only_the_useful_files_are_downloaded() -> TestResult {
    let cases: [(&Source, &[&str], &[&str]); 3] = [
        (
            &PHOSPHOR,
            &["assets/regular/acorn.svg", "src/icons.ts", "LICENSE"],
            &[
                "assets/bold/acorn-bold.svg",
                "assets/regular/sub/deep.svg",
                "README.md",
            ],
        ),
        (
            &EMOJI,
            &[
                "assets/Cat/metadata.json",
                "assets/Cat/High Contrast/cat.svg",
                "assets/Hand/Default/High Contrast/hand.svg",
                "LICENSE",
            ],
            &[
                "assets/Cat/Color/cat.svg",
                "assets/Hand/Light/High Contrast/hand.svg",
                "assets/Cat/High Contrast/x/y.svg",
            ],
        ),
        (
            &BRANDS,
            &[
                "icons/github.svg",
                "data/simple-icons.json",
                "LICENSE.md",
                "DISCLAIMER.md",
            ],
            &["icons/nested/other.svg", "README.md"],
        ),
    ];
    for (source, kept, ignored) in cases {
        let wanted = Regex::new(source.wanted)?;
        assert!(
            kept.iter().all(|path| wanted.is_match(path)),
            "{}",
            source.name
        );
        assert!(
            !ignored.iter().any(|path| wanted.is_match(path)),
            "{}",
            source.name
        );
        let is_hash = |text: &str, length| {
            text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        };
        assert!(is_hash(source.commit, 40) && is_hash(source.digest, 64) && source.revision > 0);
        assert!(source.extra.iter().all(|extra| is_hash(extra.commit, 40)));
    }
    let cache = PathBuf::from("/cache");
    assert_eq!(safe_place(&cache, "a/b c.svg")?, cache.join("a/b c.svg"));
    for path in ["../x", "a/../../x", "/etc/x", ""] {
        assert!(safe_place(&cache, path).is_err(), "{path}");
    }
    Ok(())
}

#[test]
fn names_become_file_names() {
    for (name, slug) in [
        ("1st place medal", "1st-place-medal"),
        ("Man's shoe & sock!", "man-s-shoe-sock"),
        ("  --Already-slug-- ", "already-slug"),
        ("Été !", "t"),
        ("!!!", ""),
    ] {
        assert_eq!(slugify(name), slug);
    }
}

#[test]
fn phosphor_icons_keep_their_categories_and_tags() -> TestResult {
    let built = build_phosphor(&phosphor())?;
    let icons = &built.index["icons"];
    assert_eq!(
        icons["acorn"],
        json!({"c": ["finance", "nature"], "t": ["savings", "nut"]})
    );
    assert_eq!(icons["unknown"], json!({"c": [], "t": []}));
    assert_eq!(built.svgs.len(), 2);
    assert_eq!(built.index["revision"], json!(PHOSPHOR.revision));
    for path in ["src/icons.ts", "LICENSE"] {
        assert!(
            build_phosphor(&without(&phosphor(), path)).is_err(),
            "{path}"
        );
    }
    assert!(build_phosphor(&files(&[("src/icons.ts", ICONS), ("LICENSE", "")])).is_err());
    Ok(())
}

#[test]
fn emoji_are_described_in_both_languages() -> TestResult {
    let contrast = "High Contrast/a.svg";
    let all = emoji(&[
        ("Grinning face", "😀", "Smileys & Emotion", contrast),
        (
            "Grinning Face",
            "😃",
            "New Group",
            "Default/High Contrast/b.svg",
        ),
        ("Heart on fire", "❤\u{fe0f}\u{200d}🔥", "", contrast),
        ("Only color", "🎨", "Objects", "Color/a.svg"),
    ]);
    let built = build_emoji(&all)?;
    let icons = &built.index["icons"];
    let names: Vec<&String> = built.svgs.keys().collect();
    assert_eq!(
        names,
        ["grinning-face", "grinning-face-1f600", "heart-on-fire"]
    );
    let expected = json!({"c": ["smileys"], "t": ["face", "grin", "grinning face", "visage", "sourire", "visage rieur"], "n": {"en": "grinning face", "fr": "visage rieur"}});
    assert_eq!(icons["grinning-face-1f600"], expected);
    assert_eq!(icons["grinning-face"]["c"], json!(["new-group"]));
    assert_eq!(icons["grinning-face"]["n"], json!({"en": "grinning face"}));
    assert_eq!(icons["heart-on-fire"]["c"], json!([]));
    assert_eq!(icons["heart-on-fire"]["n"]["fr"], json!("cœur en feu"));
    let license = &built.licenses[1].1;
    assert!(license.starts_with("Copyright © 1991-2025 Unicode, Inc.\n\nAll other content"));
    assert!(license.ends_with("Text.\n"));
    for path in [
        "LICENSE",
        "extra:LICENSE",
        "extra:common/annotations/fr.xml",
    ] {
        assert!(build_emoji(&without(&all, path)).is_err(), "{path}");
    }
    for (path, data) in [
        ("extra:LICENSE", "nothing"),
        ("extra:common/annotations/fr.xml", "<ldml"),
        ("assets/Grinning face/metadata.json", "{"),
    ] {
        let mut damaged = all.clone();
        damaged.insert(path.to_owned(), data.as_bytes().to_vec());
        assert!(build_emoji(&damaged).is_err(), "{path}");
    }
    Ok(())
}

#[test]
fn logos_are_found_by_title_and_alias() -> TestResult {
    let built = build_brands(&brands(), &[])?;
    let icons = &built.index["icons"];
    let expected = json!({"c": [], "t": ["dot & env", "dotenv", "point env", "twin"], "n": {"en": "Dot & Env"}});
    assert_eq!(icons["dotenv"], expected);
    assert_eq!(icons["untitled"]["n"], json!({"en": "untitled"}));
    assert_eq!(built.licenses[1], ("DISCLAIMER", "Trademarks\n".to_owned()));
    let hidden = sha256_hex(b"dotenv");
    let built = build_brands(&brands(), &[&hidden])?;
    assert_eq!(built.svgs.keys().collect::<Vec<_>>(), ["untitled"]);
    let mut damaged = brands();
    damaged.insert("data/simple-icons.json".to_owned(), b"{".to_vec());
    assert!(build_brands(&damaged, &[]).is_err());
    for path in ["data/simple-icons.json", "LICENSE.md", "DISCLAIMER.md"] {
        assert!(
            build_brands(&without(&brands(), path), &[]).is_err(),
            "{path}"
        );
    }
    for item in fs::read_dir(project().join("src/custicon/brands"))? {
        let path = item?.path();
        let name = path.file_stem().and_then(|name| name.to_str());
        let hash = sha256_hex(name.unwrap_or_default().as_bytes());
        assert!(!EXCLUDED_BRANDS.contains(&hash.as_str()), "{name:?}");
    }
    Ok(())
}

#[test]
fn the_digest_covers_names_and_contents() {
    let base = content_digest(&files(&[("a", "1"), ("b", "2")]));
    assert_eq!(base, content_digest(&files(&[("b", "2"), ("a", "1")])));
    for other in [
        files(&[("a", "1"), ("b", "3")]),
        files(&[("a", "1"), ("c", "2")]),
        files(&[("a", "1")]),
    ] {
        assert_ne!(base, content_digest(&other));
    }
    assert_ne!(
        content_digest(&files(&[("ab", "c")])),
        content_digest(&files(&[("a", "bc")]))
    );
}

#[test]
fn a_set_replaces_the_previous_one() -> TestResult {
    let target = std::env::temp_dir().join(format!("custicon-tools-{}", std::process::id()));
    fs::create_dir_all(&target)?;
    for name in ["old.svg", "LICENSE-OLD", "index.json", "kept.txt"] {
        fs::write(target.join(name), "old")?;
    }
    let built = build_phosphor(&phosphor())?;
    write_set(&target, &built)?;
    let mut names: Vec<_> = fs::read_dir(&target)?
        .map(|item| Ok(item?.file_name()))
        .collect::<Outcome<_>>()?;
    names.sort();
    assert_eq!(
        names,
        [
            "LICENSE",
            "acorn.svg",
            "index.json",
            "kept.txt",
            "unknown.svg"
        ]
    );
    let text = fs::read_to_string(target.join("index.json"))?;
    assert_eq!(serde_json::from_str::<Value>(&text)?, built.index);
    assert!(
        text.starts_with("{\"revision\":2,\"source\":\"phosphor-icons/core@")
            && text.ends_with("}\n")
    );
    fs::remove_dir_all(&target)?;
    Ok(())
}

#[test]
fn every_source_is_a_known_set() {
    let names: Vec<&str> = SOURCES.iter().map(|source| source.name).collect();
    assert_eq!(names, ["phosphor", "emoji", "brands"]);
}

#[test]
fn the_package_downloads_what_the_lock_file_says() -> TestResult {
    cargo_sources::check()?;
    let lock = |source: &str| {
        format!(
            "[[package]]\nname = \"own\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"other\"\nversion = \"2.0.0\"\nsource = \"{source}\"\nchecksum = \"abc\"\n"
        )
    };
    let text = cargo_sources::sources(&lock(
        "registry+https://github.com/rust-lang/crates.io-index",
    ))?;
    let items: Value = serde_json::from_str(&text)?;
    assert_eq!(items.as_array().map(Vec::len), Some(3));
    assert_eq!(
        items[0]["url"],
        json!("https://static.crates.io/crates/other/other-2.0.0.crate")
    );
    assert_eq!(
        items[1]["contents"],
        json!("{\"package\": \"abc\", \"files\": {}}")
    );
    assert!(cargo_sources::sources(&lock("git+https://example.org/x")).is_err());
    Ok(())
}

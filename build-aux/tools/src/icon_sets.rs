use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use regex::Regex;
use roxmltree::{Document, ParsingOptions};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::Outcome;

pub type Files = BTreeMap<String, Vec<u8>>;

const ANNOTATIONS: &str = "extra:common/annotations/fr.xml";
const UNICODE_LICENSE: &str = "extra:LICENSE";
const UNICODE_LICENSE_START: &str =
    "All other content in this repo is released under UNICODE LICENSE V3";
const VARIATION_SELECTOR: char = '\u{fe0f}';
const REGULAR_ICONS: &str = "assets/regular/";

pub const EXCLUDED_BRANDS: [&str; 3] = [
    "b5cf43ae07a7364e0c0ca9e838f01f278fc6a71c207a6f8c3de8d908608b2db1",
    "c70eca6b0f88f44d81a41311647e50fda1ac454ec04ffd442b0eb4743a993131",
    "c857d09db23e6822e3600bc06ad8d58f92ed62bc8efd81c753f77048662cb97d",
];

const GROUPS: [(&str, &str); 9] = [
    ("Smileys & Emotion", "smileys"),
    ("People & Body", "people"),
    ("Animals & Nature", "nature"),
    ("Food & Drink", "food"),
    ("Travel & Places", "travel"),
    ("Activities", "activities"),
    ("Objects", "objects"),
    ("Symbols", "symbols"),
    ("Flags", "flags"),
];

#[derive(Debug, Clone, Copy)]
pub struct Extra {
    pub repository: &'static str,
    pub commit: &'static str,
    pub paths: &'static [&'static str],
}

#[derive(Debug, Clone, Copy)]
pub struct Source {
    pub name: &'static str,
    pub repository: &'static str,
    pub commit: &'static str,
    pub digest: &'static str,
    pub revision: u32,
    pub wanted: &'static str,
    pub extra: &'static [Extra],
}

pub const PHOSPHOR: Source = Source {
    name: "phosphor",
    repository: "phosphor-icons/core",
    commit: "2b75f3ad12b420c9504ef05df8d2564a28f8500e",
    digest: "26a6c9952736b5a18acc3d2ee46f6878f78affa6256e3c9c54be8d093255a4a2",
    revision: 2,
    wanted: r"^(assets/regular/[^/]+\.svg|src/icons\.ts|LICENSE)$",
    extra: &[],
};

pub const EMOJI: Source = Source {
    name: "emoji",
    repository: "microsoft/fluentui-emoji",
    commit: "1ffb34c752ecf5d402f04cfb4b392c77f57c54bc",
    digest: "63ff4a0e1720c07e9c874e5e8ed8eeb3c12719c90900938603249bcf58fe9599",
    revision: 1,
    wanted: r"^(assets/[^/]+/(High Contrast/[^/]+\.svg|Default/High Contrast/[^/]+\.svg|metadata\.json)|LICENSE)$",
    extra: &[Extra {
        repository: "unicode-org/cldr",
        commit: "c0b65ae35609ff36b5fd593fdb0176ba092054f8",
        paths: &["common/annotations/fr.xml", "LICENSE"],
    }],
};

pub const BRANDS: Source = Source {
    name: "brands",
    repository: "simple-icons/simple-icons",
    commit: "9e2437ce2d46aa8054d8a00ac63370a44cf5e71a",
    digest: "7bca1b153166857a450bf4e08206f1e3e212cf1d9203cff719d233333751f2d5",
    revision: 1,
    wanted: r"^(icons/[^/]+\.svg|data/simple-icons\.json|LICENSE\.md|DISCLAIMER\.md)$",
    extra: &[],
};

pub const SOURCES: [Source; 3] = [PHOSPHOR, EMOJI, BRANDS];

#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub svgs: BTreeMap<String, Vec<u8>>,
    pub licenses: Vec<(&'static str, String)>,
    pub index: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Description {
    pub categories: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    pub keywords: Vec<String>,
    pub name: String,
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn content_digest(files: &Files) -> String {
    let mut names: Vec<&String> = files.keys().collect();
    names.sort_unstable();
    let mut text = Vec::new();
    for name in names {
        text.extend_from_slice(name.as_bytes());
        text.push(0);
        text.extend_from_slice(sha256_hex(&files[name]).as_bytes());
        text.push(b'\n');
    }
    sha256_hex(&text)
}

pub fn slugify(text: &str) -> String {
    let lowered = text.to_lowercase();
    let parts = lowered.split(|letter: char| !letter.is_ascii_alphanumeric());
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    parts.join("-")
}

fn plain_glyph(glyph: &str) -> String {
    glyph.replace(VARIATION_SELECTOR, "")
}

fn unique(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .collect()
}

fn need(files: &Files, path: &str) -> Outcome<String> {
    let data = files
        .get(path)
        .ok_or_else(|| format!("{path} is missing from the downloaded files"))?;
    Ok(String::from_utf8(data.clone())?)
}

fn index(source: &Source, icons: Map<String, Value>) -> Value {
    let mut origin = format!("{}@{}", source.repository, source.commit);
    for extra in source.extra {
        origin.push_str(&format!("; {}@{}", extra.repository, extra.commit));
    }
    json!({"revision": source.revision, "source": origin, "icons": icons})
}

pub fn parse_icons(text: &str) -> Outcome<HashMap<String, Description>> {
    let entry = Regex::new(r#"(?s)name: "([^"]+)",.*?categories: \[(.*?)\],.*?tags: \[(.*?)\],"#)?;
    let category = Regex::new(r"IconCategory\.([A-Z_]+)")?;
    let tag = Regex::new(r#""([^"]*)""#)?;
    let all = |pattern: &Regex, text: &str| -> Vec<String> {
        let found = pattern.captures_iter(text);
        found.map(|groups| groups[1].to_owned()).collect()
    };
    let mut entries = HashMap::new();
    for groups in entry.captures_iter(text) {
        let categories = all(&category, &groups[2]).into_iter();
        let mut tags = all(&tag, &groups[3]);
        tags.retain(|tag| !tag.starts_with('*'));
        let categories = categories.map(|name| name.to_lowercase()).collect();
        entries.insert(groups[1].to_owned(), Description { categories, tags });
    }
    Ok(entries)
}

pub fn build_phosphor(files: &Files) -> Outcome<Built> {
    let icons = files.iter().filter_map(|(path, data)| {
        let name = path.strip_prefix(REGULAR_ICONS)?.strip_suffix(".svg")?;
        Some((name.to_owned(), data.clone()))
    });
    let svgs: BTreeMap<String, Vec<u8>> = icons.collect();
    if svgs.is_empty() {
        return Err("the archive does not contain the regular icons".into());
    }
    let entries = parse_icons(&need(files, "src/icons.ts")?)?;
    let mut described = Map::new();
    for name in svgs.keys() {
        let Description { categories, tags } = entries.get(name).cloned().unwrap_or_default();
        described.insert(name.clone(), json!({"c": categories, "t": tags}));
    }
    Ok(Built {
        svgs,
        licenses: vec![("LICENSE", need(files, "LICENSE")?)],
        index: index(&PHOSPHOR, described),
    })
}

pub fn parse_annotations(text: &str) -> Outcome<HashMap<String, Annotation>> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options)?;
    let mut found: HashMap<String, Annotation> = HashMap::new();
    for node in document.descendants() {
        if !node.has_tag_name("annotation") {
            continue;
        }
        let glyph = plain_glyph(node.attribute("cp").unwrap_or_default());
        let text = node.text().unwrap_or_default().trim();
        if glyph.is_empty() || text.is_empty() {
            continue;
        }
        let entry = found.entry(glyph).or_default();
        if node.attribute("type") == Some("tts") {
            entry.name = text.to_owned();
        } else {
            let words = text.split('|').map(str::trim);
            let words = words.filter(|word| !word.is_empty());
            entry.keywords = words.map(str::to_owned).collect();
        }
    }
    Ok(found)
}

fn unicode_license(text: &str, annotations: &str) -> Outcome<String> {
    let start = text.find(UNICODE_LICENSE_START);
    let start = start.ok_or("the Unicode license cannot be found")?;
    let years = Regex::new(r"Copyright © (\d{4}-\d{4} )Unicode, Inc\.")?;
    let years = years.captures(annotations).map(|found| found[1].to_owned());
    let years = years.unwrap_or_default();
    let license = text[start..].trim();
    Ok(format!("Copyright © {years}Unicode, Inc.\n\n{license}\n"))
}

fn emoji_icon<'a>(files: &'a Files, folder: &str) -> Option<&'a Vec<u8>> {
    ["High Contrast/", "Default/High Contrast/"]
        .iter()
        .find_map(|place| {
            let prefix = format!("assets/{folder}/{place}");
            let following = files.range(prefix.clone()..);
            let mut inside = following.take_while(|(path, _)| path.starts_with(&prefix));
            inside
                .find(|(path, _)| path.ends_with(".svg"))
                .map(|(_, data)| data)
        })
}

pub fn build_emoji(files: &Files) -> Outcome<Built> {
    let french = need(files, ANNOTATIONS)?;
    let annotations = parse_annotations(&french)?;
    let folders: HashSet<&str> = files
        .keys()
        .filter_map(|path| Some(path.strip_prefix("assets/")?.split_once('/')?.0))
        .collect();
    let mut folders: Vec<&str> = folders.into_iter().collect();
    folders.sort_unstable();
    let mut svgs = BTreeMap::new();
    let mut described = BTreeMap::new();
    for folder in folders {
        let metadata = files.get(&format!("assets/{folder}/metadata.json"));
        let (Some(icon), Some(metadata)) = (emoji_icon(files, folder), metadata) else {
            continue;
        };
        let metadata: Value = serde_json::from_slice(metadata)
            .map_err(|_| format!("assets/{folder}/metadata.json cannot be read"))?;
        let text = |key: &str| {
            metadata
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let glyph = plain_glyph(text("glyph"));
        let english = if text("cldr").is_empty() {
            folder
        } else {
            text("cldr")
        };
        let mut name = slugify(english);
        if name.is_empty() {
            name = slugify(folder);
        }
        if svgs.contains_key(&name) {
            let codes: Vec<String> = glyph
                .chars()
                .map(|letter| format!("{:x}", u32::from(letter)))
                .collect();
            let suffix = if codes.is_empty() {
                "x".to_owned()
            } else {
                codes.join("-")
            };
            name = format!("{name}-{suffix}");
        }
        let french = annotations.get(&glyph).cloned().unwrap_or_default();
        let keywords = metadata.get("keywords").and_then(Value::as_array);
        let keywords = keywords.into_iter().flatten().filter_map(Value::as_str);
        let mut words: Vec<String> = keywords.map(str::to_lowercase).collect();
        words.push(english.to_lowercase());
        words.extend(french.keywords.iter().map(|word| word.to_lowercase()));
        words.push(french.name.to_lowercase());
        let mut names = json!({"en": english});
        if !french.name.is_empty() {
            names["fr"] = json!(french.name);
        }
        let group = text("group");
        let known = GROUPS.iter().find(|(label, _)| *label == group);
        let category = known.map_or_else(|| slugify(group), |(_, short)| (*short).to_owned());
        let categories = if group.is_empty() {
            vec![]
        } else {
            vec![category]
        };
        svgs.insert(name.clone(), icon.clone());
        described.insert(
            name,
            json!({"c": categories, "t": unique(words), "n": names}),
        );
    }
    let license = unicode_license(&need(files, UNICODE_LICENSE)?, &french)?;
    Ok(Built {
        svgs,
        licenses: vec![
            ("LICENSE", need(files, "LICENSE")?),
            ("LICENSE-CLDR", license),
        ],
        index: index(&EMOJI, described.into_iter().collect()),
    })
}

fn aliases(entry: &Value) -> Vec<String> {
    let Some(aliases) = entry.get("aliases") else {
        return Vec::new();
    };
    let known = aliases.get("aka").and_then(Value::as_array);
    let local = aliases.get("loc").and_then(Value::as_object);
    let twins = aliases.get("dup").and_then(Value::as_array);
    known
        .into_iter()
        .flatten()
        .chain(local.into_iter().flat_map(Map::values))
        .chain(
            twins
                .into_iter()
                .flatten()
                .filter_map(|twin| twin.get("title")),
        )
        .filter_map(Value::as_str)
        .map(str::to_lowercase)
        .collect()
}

fn title_of(svg: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(svg);
    let document = Document::parse(&text).ok()?;
    let mut nodes = document.descendants();
    let title = nodes.find(|node| node.tag_name().name() == "title")?;
    Some(title.text().unwrap_or_default().trim().to_owned())
}

pub fn build_brands(files: &Files, excluded: &[&str]) -> Outcome<Built> {
    let data: Value = serde_json::from_str(&need(files, "data/simple-icons.json")?)
        .map_err(|error| format!("data/simple-icons.json cannot be read: {error}"))?;
    let known: HashMap<&str, Vec<String>> = data
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((entry.get("title")?.as_str()?, aliases(entry))))
        .collect();
    let mut svgs = BTreeMap::new();
    let mut described = Map::new();
    for (path, content) in files {
        let name = path.strip_prefix("icons/");
        let Some(slug) = name.and_then(|name| name.strip_suffix(".svg")) else {
            continue;
        };
        if excluded.contains(&sha256_hex(slug.as_bytes()).as_str()) {
            continue;
        }
        let title = title_of(content).unwrap_or_else(|| slug.to_owned());
        let mut words = vec![title.to_lowercase(), slug.to_owned()];
        words.extend(known.get(title.as_str()).cloned().unwrap_or_default());
        svgs.insert(slug.to_owned(), content.clone());
        described.insert(
            slug.to_owned(),
            json!({"c": [], "t": unique(words), "n": {"en": title}}),
        );
    }
    if svgs.is_empty() {
        return Err("the archive does not contain any logo".into());
    }
    described.sort_keys();
    Ok(Built {
        svgs,
        licenses: vec![
            ("LICENSE", need(files, "LICENSE.md")?),
            ("DISCLAIMER", need(files, "DISCLAIMER.md")?),
        ],
        index: index(&BRANDS, described),
    })
}

pub fn build(source: &Source, files: &Files) -> Outcome<Built> {
    match source.name {
        "phosphor" => build_phosphor(files),
        "emoji" => build_emoji(files),
        _ => build_brands(files, &EXCLUDED_BRANDS),
    }
}

fn is_generated(name: &str) -> bool {
    name.ends_with(".svg")
        || name.starts_with("LICENSE")
        || name.starts_with("DISCLAIMER")
        || name == "index.json"
}

pub fn write_set(target: &Path, built: &Built) -> Outcome<()> {
    fs::create_dir_all(target)?;
    for item in fs::read_dir(target)? {
        let item = item?;
        if item.file_name().to_str().is_some_and(is_generated) {
            fs::remove_file(item.path())?;
        }
    }
    for (name, data) in &built.svgs {
        fs::write(target.join(format!("{name}.svg")), data)?;
    }
    for (name, text) in &built.licenses {
        fs::write(target.join(name), text)?;
    }
    fs::write(target.join("index.json"), format!("{}\n", built.index))?;
    Ok(())
}

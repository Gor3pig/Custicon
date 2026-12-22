use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gio::glib;
use serde_json::Value;

use crate::customsets;
use crate::error::{CusticonError, Result};
use crate::numfmt::{py_split_whitespace, py_strip};
use crate::textutil::normalize_text;

pub const DEFAULT_LIMIT: usize = 200;
pub const PHOSPHOR: &str = "phosphor";
pub const EMOJI: &str = "emoji";
pub const BRANDS: &str = "brands";

const SVG_SUFFIX: &str = ".svg";
const INDEX_NAME: &str = "index.json";
const RENAMED: [(&str, &str); 1] = [("phone-handset", "phone")];
const MIN_TAG_QUERY: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    French,
}

impl Language {
    pub fn current() -> Self {
        match glib::language_names().first() {
            Some(name) if name.starts_with("fr") => Self::French,
            _ => Self::English,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Exact,
    Prefix,
    Inside,
    Word,
    Tag,
}

#[derive(Debug, Clone, Default)]
struct Icon {
    tags: Vec<String>,
    folded: Vec<String>,
    categories: Vec<String>,
    labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct Catalog {
    icons: BTreeMap<String, Icon>,
    revision: i64,
    source: String,
}

#[derive(Debug, Clone)]
pub struct IconSet {
    key: String,
    prefix: String,
    directory: PathBuf,
    titles: [String; 2],
    is_user: bool,
    catalog: OnceLock<Catalog>,
}

fn texts(value: Option<&Value>) -> Vec<String> {
    let items = value.and_then(Value::as_array).into_iter().flatten();
    items.filter_map(Value::as_str).map(str::to_owned).collect()
}

impl Icon {
    fn from_value(value: &Value) -> Self {
        let tags = texts(value.get("t"));
        let labels = value.get("n").and_then(Value::as_object);
        Self {
            folded: tags.iter().map(|tag| normalize_text(tag)).collect(),
            tags,
            categories: texts(value.get("c")),
            labels: labels
                .into_iter()
                .flatten()
                .filter_map(|(code, label)| Some((code.clone(), label.as_str()?.to_owned())))
                .filter(|(_, label)| !label.is_empty())
                .collect(),
        }
    }

    fn from_file_name(name: &str) -> Self {
        let spaced: Vec<&str> = name
            .split(['-', '_', '.'])
            .filter(|p| !p.is_empty())
            .collect();
        let mut text = spaced.join(" ");
        if name.starts_with(['-', '_', '.']) {
            text.insert(0, ' ');
        }
        if name.ends_with(['-', '_', '.']) && !spaced.is_empty() {
            text.push(' ');
        }
        Self {
            folded: vec![normalize_text(&text)],
            ..Self::default()
        }
    }

    fn rank(&self, name: &str, needle: &str) -> Option<Rank> {
        if name == needle {
            return Some(Rank::Exact);
        }
        if name.starts_with(needle) {
            return Some(Rank::Prefix);
        }
        if name.contains(needle) {
            return Some(Rank::Inside);
        }
        if needle.chars().count() < MIN_TAG_QUERY {
            return None;
        }
        let is_word = |tag: &String| py_split_whitespace(tag).any(|word| word == needle);
        if self.folded.iter().any(is_word) {
            return Some(Rank::Word);
        }
        let is_part = self.folded.iter().any(|tag| tag.contains(needle));
        is_part.then_some(Rank::Tag)
    }
}

fn read_index(directory: &Path) -> Option<(BTreeMap<String, Icon>, i64, String)> {
    let index: Value = serde_json::from_slice(&fs::read(directory.join(INDEX_NAME)).ok()?).ok()?;
    let icons = index.get("icons")?.as_object()?;
    let revision = index.get("revision")?.as_i64()?;
    let source = index.get("source").and_then(Value::as_str);
    let icons = icons
        .iter()
        .filter(|(_, entry)| entry.is_object())
        .map(|(name, entry)| (name.clone(), Icon::from_value(entry)))
        .collect();
    Some((icons, revision, source.unwrap_or_default().to_owned()))
}

impl IconSet {
    fn new(key: &str, prefix: &str, directory: PathBuf, titles: [&str; 2], is_user: bool) -> Self {
        Self {
            key: key.to_owned(),
            prefix: prefix.to_owned(),
            directory,
            titles: titles.map(str::to_owned),
            is_user,
            catalog: OnceLock::new(),
        }
    }

    fn present(&self) -> HashSet<String> {
        fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|item| !self.is_user || customsets::is_set_icon(&item.path()))
            .filter_map(|item| {
                let name = item.file_name().into_string().ok()?;
                name.strip_suffix(SVG_SUFFIX).map(str::to_owned)
            })
            .collect()
    }

    fn catalog(&self) -> &Catalog {
        self.catalog.get_or_init(|| {
            let present = self.present();
            let index = read_index(&self.directory);
            let (indexed, revision, source) =
                index.unwrap_or_else(|| (BTreeMap::new(), 1, String::new()));
            let mut icons = indexed;
            if self.is_user || icons.is_empty() {
                icons = present
                    .into_iter()
                    .map(|name| {
                        let icon = if self.is_user {
                            Icon::from_file_name(&name)
                        } else {
                            Icon::default()
                        };
                        (name, icon)
                    })
                    .collect();
            } else {
                icons.retain(|name, _| present.contains(name));
            }
            Catalog {
                icons,
                revision,
                source,
            }
        })
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn is_user(&self) -> bool {
        self.is_user
    }

    pub fn revision(&self) -> i64 {
        self.catalog().revision
    }

    pub fn source(&self) -> &str {
        &self.catalog().source
    }

    pub fn owns(&self, name: &str) -> bool {
        name.starts_with(&self.prefix)
    }

    fn icon(&self, name: &str) -> Option<&Icon> {
        self.catalog().icons.get(name.strip_prefix(&self.prefix)?)
    }

    fn full_name(&self, short: &str) -> String {
        format!("{}{short}", self.prefix)
    }

    pub fn all_names(&self) -> Vec<String> {
        let icons = self.catalog().icons.keys();
        icons.map(|short| self.full_name(short)).collect()
    }

    pub fn tags(&self, name: &str) -> &[String] {
        self.icon(name)
            .map(|icon| icon.tags.as_slice())
            .unwrap_or_default()
    }

    pub fn categories(&self) -> Vec<String> {
        let icons = self.catalog().icons.values();
        let found: std::collections::BTreeSet<&String> =
            icons.flat_map(|icon| &icon.categories).collect();
        found.into_iter().cloned().collect()
    }

    pub fn names_in_category(&self, category: &str) -> Vec<String> {
        let icons = self.catalog().icons.iter();
        icons
            .filter(|(_, icon)| icon.categories.iter().any(|present| present == category))
            .map(|(short, _)| self.full_name(short))
            .collect()
    }

    pub fn label(&self, name: &str, language: Language) -> String {
        let labels = self.icon(name).map(|icon| &icon.labels);
        labels
            .and_then(|labels| {
                labels
                    .get(language.code())
                    .or_else(|| labels.get(Language::English.code()))
            })
            .cloned()
            .unwrap_or_else(|| {
                let short = name.strip_prefix(&self.prefix).unwrap_or_default();
                short.replace('-', " ")
            })
    }

    pub fn title(&self, language: Language) -> &str {
        let [english, french] = &self.titles;
        match language {
            Language::English => english,
            Language::French => french,
        }
    }

    pub fn search(&self, query: &str, limit: usize, worst: Rank) -> Vec<String> {
        let needle = normalize_text(py_strip(query));
        let icons = &self.catalog().icons;
        if needle.is_empty() {
            return icons
                .keys()
                .take(limit)
                .map(|short| self.full_name(short))
                .collect();
        }
        let mut ranked: Vec<(Rank, &String)> = icons
            .iter()
            .filter_map(|(name, icon)| Some((icon.rank(name, &needle)?, name)))
            .filter(|(rank, _)| *rank <= worst)
            .collect();
        ranked.sort_unstable();
        ranked.truncate(limit);
        ranked
            .into_iter()
            .map(|(_, short)| self.full_name(short))
            .collect()
    }

    pub fn file(&self, name: &str) -> Result<PathBuf> {
        let missing =
            || CusticonError::IconNotFound(format!("{name} not found in the {} set", self.key));
        let mut short = name.strip_prefix(&self.prefix).ok_or_else(missing)?;
        if self.key == PHOSPHOR {
            let renamed = RENAMED.iter().find(|(old, _)| *old == short);
            short = renamed.map_or(short, |(_, new)| *new);
        }
        if !self.catalog().icons.contains_key(short) {
            return Err(missing());
        }
        let path = self.directory.join(format!("{short}{SVG_SUFFIX}"));
        if self.is_user && !customsets::is_set_icon(&path) {
            return Err(missing());
        }
        Ok(path)
    }
}

#[derive(Debug, Clone)]
pub struct IconSets {
    built_in: Arc<[IconSet; 3]>,
    user_root: Option<PathBuf>,
    user: OnceLock<Vec<IconSet>>,
}

impl IconSets {
    pub fn new(root: &Path, user_root: Option<PathBuf>) -> Self {
        let built_in = |key: &str, prefix: &str, titles| {
            IconSet::new(key, prefix, root.join(key), titles, false)
        };
        Self {
            built_in: Arc::new([
                built_in(PHOSPHOR, "phosphor:", ["Phosphor", "Phosphor"]),
                built_in(EMOJI, "emoji:", ["Emoji", "Émoji"]),
                built_in(BRANDS, "brand:", ["Brand", "Marque"]),
            ]),
            user_root,
            user: OnceLock::new(),
        }
    }

    pub fn refreshed(&self) -> Self {
        Self {
            built_in: Arc::clone(&self.built_in),
            user_root: self.user_root.clone(),
            user: OnceLock::new(),
        }
    }

    pub fn user_sets(&self) -> &[IconSet] {
        self.user.get_or_init(|| {
            let Some(root) = &self.user_root else {
                return Vec::new();
            };
            customsets::list_sets(root)
                .into_iter()
                .map(|info| {
                    let key = info.key();
                    let prefix = format!("{key}:");
                    let titles = [info.name.as_str(), info.name.as_str()];
                    IconSet::new(&key, &prefix, root.join(&info.slug), titles, true)
                })
                .collect()
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = &IconSet> {
        self.built_in.iter().chain(self.user_sets())
    }

    pub fn get(&self, key: &str) -> Option<&IconSet> {
        self.iter().find(|set| set.key == key)
    }

    pub fn for_name(&self, name: &str) -> Option<&IconSet> {
        self.iter().find(|set| set.owns(name))
    }

    pub fn search(&self, key: &str, query: &str, limit: usize, worst: Rank) -> Vec<String> {
        self.get(key)
            .map(|set| set.search(query, limit, worst))
            .unwrap_or_default()
    }

    pub fn display_name(&self, name: &str, language: Language) -> String {
        self.for_name(name).map_or_else(
            || name.to_owned(),
            |set| format!("{} ({})", set.label(name, language), set.title(language)),
        )
    }
}

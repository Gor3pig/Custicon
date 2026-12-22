use std::collections::HashSet;
use std::fs;

use gio::glib;
use serde_json::{Value, json};

use crate::error::{CusticonError, Result};
use crate::registry::{Settings, is_flat};
use crate::store::Store;

pub const MIN_WINDOW_SIZE: i64 = 360;
pub const MAX_WINDOW_SIZE: i64 = 10000;
pub const MAX_RECENT: usize = 12;
pub const MAX_FAVORITES: usize = 60;
pub const MAX_NAME_LENGTH: usize = 100;
pub const MAX_STYLES: usize = 50;
pub const MAX_STYLE_NAME: usize = 40;

const DEFAULTS_NAME: &str = "defaults.json";
const PICKER_NAME: &str = "picker.json";
const WINDOW_NAME: &str = "window.json";
const APPEARANCE_NAME: &str = "appearance.json";
const STYLES_NAME: &str = "styles.json";
const STYLES_VERSION: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorScheme {
    #[default]
    System,
    Light,
    Dark,
}

impl ColorScheme {
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::System, Self::Light, Self::Dark]
            .into_iter()
            .find(|scheme| scheme.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PickerMemory {
    pub recent: Vec<String>,
    pub favorites: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    pub width: i64,
    pub height: i64,
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub name: String,
    pub appearance: Settings,
}

fn clean_names<'a>(values: impl IntoIterator<Item = &'a str>, limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|name| (1..=MAX_NAME_LENGTH).contains(&name.chars().count()))
        .filter(|name| !name.contains('\0') && seen.insert(*name))
        .take(limit)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn stored_names(document: &Value, key: &str, limit: usize) -> Vec<String> {
    let values = document.get(key).and_then(Value::as_array);
    clean_names(
        values.into_iter().flatten().filter_map(Value::as_str),
        limit,
    )
}

fn is_window_length(value: i64) -> bool {
    (MIN_WINDOW_SIZE..=MAX_WINDOW_SIZE).contains(&value)
}

fn is_blank(character: char) -> bool {
    character.is_whitespace() || ('\x1c'..='\x1f').contains(&character)
}

fn encode(document: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(document).map_err(CusticonError::store)
}

pub fn dump_styles(styles: &[Style]) -> Result<Vec<u8>> {
    let items: Vec<Value> = styles
        .iter()
        .map(|style| json!({"name": style.name, "appearance": style.appearance}))
        .collect();
    encode(&json!({"version": STYLES_VERSION, "styles": items}))
}

pub fn parse_styles(data: &[u8]) -> Result<Vec<Style>> {
    let document: Value = serde_json::from_slice(data).map_err(CusticonError::store)?;
    if document.get("version").and_then(Value::as_f64) != Some(STYLES_VERSION as f64) {
        return Err(CusticonError::store("unsupported styles file"));
    }
    let items = document
        .get("styles")
        .and_then(Value::as_array)
        .filter(|items| items.len() <= MAX_STYLES)
        .ok_or_else(|| CusticonError::store("invalid list of styles"))?;
    let mut names = HashSet::new();
    items
        .iter()
        .map(|item| {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| (1..=MAX_STYLE_NAME).contains(&name.chars().count()))
                .filter(|name| !name.starts_with(is_blank) && !name.ends_with(is_blank))
                .ok_or_else(|| CusticonError::store("invalid style name"))?;
            let appearance = item
                .get("appearance")
                .and_then(Value::as_object)
                .filter(|appearance| is_flat(appearance))
                .filter(|_| names.insert(glib::casefold(name)))
                .ok_or_else(|| CusticonError::store("invalid style"))?;
            Ok(Style {
                name: name.to_owned(),
                appearance: appearance.clone(),
            })
        })
        .collect()
}

impl Store {
    fn read_document(&self, name: &str) -> Option<Value> {
        let data = fs::read(self.root().join(name)).ok()?;
        serde_json::from_slice(&data).ok()
    }

    fn write_document(&self, name: &str, document: &Value) -> Result<()> {
        self.write_file(&self.root().join(name), &encode(document)?)
    }

    pub fn load_defaults(&self) -> Option<Settings> {
        match self.read_document(DEFAULTS_NAME)? {
            Value::Object(values) if is_flat(&values) => Some(values),
            _ => None,
        }
    }

    pub fn save_defaults(&self, values: &Settings) -> Result<()> {
        self.write_document(DEFAULTS_NAME, &json!(values))
    }

    pub fn load_picker(&self) -> PickerMemory {
        let document = self.read_document(PICKER_NAME).unwrap_or_default();
        PickerMemory {
            recent: stored_names(&document, "recent", MAX_RECENT),
            favorites: stored_names(&document, "favorites", MAX_FAVORITES),
        }
    }

    pub fn save_picker(&self, memory: &PickerMemory) -> Result<()> {
        let recent = clean_names(memory.recent.iter().map(String::as_str), MAX_RECENT);
        let favorites = clean_names(memory.favorites.iter().map(String::as_str), MAX_FAVORITES);
        self.write_document(
            PICKER_NAME,
            &json!({"recent": recent, "favorites": favorites}),
        )
    }

    pub fn load_window(&self) -> Option<WindowState> {
        let document = self.read_document(WINDOW_NAME)?;
        let length = |key| {
            let value = document.get(key).and_then(Value::as_i64)?;
            is_window_length(value).then_some(value)
        };
        Some(WindowState {
            width: length("width")?,
            height: length("height")?,
            maximized: document.get("maximized") == Some(&Value::Bool(true)),
        })
    }

    pub fn save_window(&self, state: WindowState) -> Result<()> {
        if !is_window_length(state.width) || !is_window_length(state.height) {
            return Err(CusticonError::store("unusable window size"));
        }
        self.write_document(
            WINDOW_NAME,
            &json!({"width": state.width, "height": state.height, "maximized": state.maximized}),
        )
    }

    pub fn load_color_scheme(&self) -> ColorScheme {
        self.read_document(APPEARANCE_NAME)
            .and_then(|document| ColorScheme::from_name(document.get("color_scheme")?.as_str()?))
            .unwrap_or_default()
    }

    pub fn save_color_scheme(&self, scheme: ColorScheme) -> Result<()> {
        self.write_document(APPEARANCE_NAME, &json!({"color_scheme": scheme.name()}))
    }

    pub fn load_styles(&self) -> Vec<Style> {
        fs::read(self.root().join(STYLES_NAME))
            .ok()
            .and_then(|data| parse_styles(&data).ok())
            .unwrap_or_default()
    }

    pub fn save_styles(&self, styles: &[Style]) -> Result<()> {
        self.write_file(&self.root().join(STYLES_NAME), &dump_styles(styles)?)
    }
}

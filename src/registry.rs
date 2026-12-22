use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::error::{CusticonError, Result};

pub const REGISTRY_VERSION: u64 = 1;
pub const DIGEST_LENGTH: usize = 32;

pub type Settings = Map<String, Value>;
pub type Entries = BTreeMap<String, Entry>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backend {
    #[default]
    Gvfs,
    Directory,
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gvfs => "gvfs",
            Self::Directory => "directory",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Gvfs, Self::Directory]
            .into_iter()
            .find(|backend| backend.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub folder: String,
    pub digest: String,
    pub theme: String,
    pub color: String,
    pub settings: Settings,
    pub previous: Option<String>,
    pub backend: Backend,
    pub directory_created: bool,
}

impl Entry {
    pub fn glyph_copy(&self) -> Option<&str> {
        self.settings.get("glyph_copy").and_then(Value::as_str)
    }

    fn check(&self) -> Result<()> {
        if !self.folder.starts_with('/') || self.folder.contains('\0') {
            return Err(CusticonError::store("the folder must be an absolute path"));
        }
        if !is_digest(&self.digest) {
            return Err(CusticonError::store("invalid digest"));
        }
        if !is_flat(&self.settings) {
            return Err(CusticonError::store("settings must be a flat mapping"));
        }
        Ok(())
    }

    fn from_value(value: &Value) -> Result<Self> {
        let backend = match value.get("backend") {
            None => Backend::default(),
            Some(name) => name
                .as_str()
                .and_then(Backend::from_name)
                .ok_or_else(|| CusticonError::store("unknown icon backend"))?,
        };
        let directory_created = match value.get("directory_created") {
            None => false,
            Some(flag) => flag
                .as_bool()
                .ok_or_else(|| CusticonError::store("directory_created must be a boolean"))?,
        };
        let previous = match value.get("previous") {
            Some(Value::Null) => None,
            Some(Value::String(uri)) => Some(uri.clone()),
            _ => return Err(CusticonError::store("previous must be a string or null")),
        };
        let settings = value
            .get("settings")
            .and_then(Value::as_object)
            .ok_or_else(|| CusticonError::store("settings must be a flat mapping"))?;
        let entry = Self {
            folder: text_field(value, "folder")?,
            digest: text_field(value, "digest")?,
            theme: text_field(value, "theme")?,
            color: text_field(value, "color")?,
            settings: settings.clone(),
            previous,
            backend,
            directory_created,
        };
        entry.check()?;
        Ok(entry)
    }

    fn to_value(&self) -> Value {
        let mut document = json!({
            "folder": self.folder,
            "digest": self.digest,
            "theme": self.theme,
            "color": self.color,
            "settings": self.settings,
            "previous": self.previous,
        });
        if self.backend != Backend::default() {
            document["backend"] = json!(self.backend.name());
        }
        if self.directory_created {
            document["directory_created"] = json!(true);
        }
        document
    }
}

fn text_field(value: &Value, name: &str) -> Result<String> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| CusticonError::store(format!("{name} must be a string")))
}

pub fn is_digest(text: &str) -> bool {
    text.len() == DIGEST_LENGTH && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_flat(values: &Settings) -> bool {
    !values.values().any(|v| v.is_array() || v.is_object())
}

pub fn parse(data: &[u8]) -> Result<Entries> {
    let document: Value = serde_json::from_slice(data).map_err(CusticonError::store)?;
    if document.get("version").and_then(Value::as_f64) != Some(REGISTRY_VERSION as f64) {
        return Err(CusticonError::store("unsupported registry"));
    }
    document
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| CusticonError::store("entries must be a list"))?
        .iter()
        .map(|item| Entry::from_value(item).map(|entry| (entry.folder.clone(), entry)))
        .collect()
}

pub fn serialize(entries: &Entries) -> Result<Vec<u8>> {
    for entry in entries.values() {
        entry.check()?;
    }
    let items: Vec<Value> = entries.values().map(Entry::to_value).collect();
    let document = json!({"version": REGISTRY_VERSION, "entries": items});
    serde_json::to_vec_pretty(&document).map_err(CusticonError::store)
}

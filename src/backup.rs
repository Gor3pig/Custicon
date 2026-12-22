use serde_json::{Value, json};

use crate::error::{CusticonError, Result};
use crate::preferences::{PickerMemory, Style};
use crate::registry::{Entry, Settings};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FOLDERS: usize = 5000;

const FORMAT: &str = "custicon-backup";
const VERSION: i64 = 1;
const EXCLUDED_SETTING: &str = "glyph_copy";

fn refused() -> CusticonError {
    CusticonError::store("this is not a Custicon backup file")
}

pub fn dump<'a>(
    app_version: &str,
    entries: impl IntoIterator<Item = &'a Entry>,
    styles: &[Style],
    defaults: Option<&Settings>,
    picker: &PickerMemory,
) -> Result<Vec<u8>> {
    let folders: Vec<Value> = entries
        .into_iter()
        .map(|entry| {
            let mut settings = entry.settings.clone();
            settings.shift_remove(EXCLUDED_SETTING);
            json!({"folder": entry.folder, "settings": settings})
        })
        .collect();
    let styles: Vec<Value> = styles
        .iter()
        .map(|style| json!({"name": style.name, "appearance": style.appearance}))
        .collect();
    let document = json!({
        "format": FORMAT,
        "version": VERSION,
        "created_by": app_version,
        "folders": folders,
        "styles": styles,
        "defaults": defaults,
        "picker": {"recent": picker.recent, "favorites": picker.favorites},
    });
    serde_json::to_vec_pretty(&document).map_err(CusticonError::store)
}

pub fn parse(data: &[u8]) -> Result<Value> {
    if data.len() > MAX_BYTES {
        return Err(CusticonError::store("this backup file is too large"));
    }
    let document: Value = serde_json::from_slice(data).map_err(|_| refused())?;
    if document.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(refused());
    }
    let version = document
        .get("version")
        .and_then(Value::as_i64)
        .filter(|version| *version >= 1)
        .ok_or_else(refused)?;
    if version > VERSION {
        return Err(CusticonError::store(
            "this backup was made by a newer version of Custicon",
        ));
    }
    match document.get("folders") {
        None => Ok(document),
        Some(Value::Array(folders)) if folders.len() <= MAX_FOLDERS => Ok(document),
        Some(_) => Err(refused()),
    }
}

pub fn folder_items(document: &Value) -> impl Iterator<Item = (&str, &Settings)> {
    let folders = document.get("folders").and_then(Value::as_array);
    folders.into_iter().flatten().filter_map(|item| {
        let folder = item.get("folder")?.as_str()?;
        let settings = item.get("settings")?.as_object()?;
        let is_usable = !folder.is_empty() && !folder.contains('\0');
        is_usable.then_some((folder, settings))
    })
}

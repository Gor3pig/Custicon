use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use gio::glib;
use serde_json::Value;

use crate::backup;
use crate::error::{CusticonError, Result};
use crate::folders::resolve;
use crate::input::{os_error_text, read_icon_bytes};
use crate::numfmt::py_strip;
use crate::preferences::{
    ColorScheme, MAX_NAME_LENGTH, MAX_STYLE_NAME, MAX_STYLES, PickerMemory, Style, WindowState,
    dump_styles, stored_names,
};
use crate::registry::{Backend, Settings as Stored};
use crate::reports::{BackupSummary, RestoreReport, Status};
use crate::service::{Service, write_export};
use crate::settings::{Settings, clean_appearance};

const MAX_RESTORED_NAMES: usize = 1000;

fn is_usable_name(name: &str) -> bool {
    (1..=MAX_NAME_LENGTH).contains(&name.chars().count()) && !name.contains('\0')
}

fn is_style_name(name: &str) -> bool {
    (1..=MAX_STYLE_NAME).contains(&name.chars().count())
}

fn valid_style(item: &Value) -> Option<Style> {
    let name = py_strip(item.get("name")?.as_str()?);
    let appearance = clean_appearance(item.get("appearance")?.as_object()?)?;
    is_style_name(name).then(|| Style {
        name: name.to_owned(),
        appearance,
    })
}

fn not_a_styles_file() -> CusticonError {
    CusticonError::store("this is not a Custicon styles file")
}

fn read_backup(path: &Path) -> Result<Value> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| {
            file.take(backup::MAX_BYTES as u64 + 1)
                .read_to_end(&mut data)
        })
        .map_err(|error| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            CusticonError::store(format!("cannot read {name}: {}", os_error_text(&error)))
        })?;
    backup::parse(&data)
}

impl Service {
    pub fn remembered_appearance(&self) -> Stored {
        self.store()
            .load_defaults()
            .and_then(|stored| clean_appearance(&stored))
            .unwrap_or_default()
    }

    pub fn remember_appearance(&self, settings: &Settings) -> bool {
        self.store().save_defaults(&settings.appearance()).is_ok()
    }

    pub fn window_state(&self) -> Option<WindowState> {
        self.store().load_window()
    }

    pub fn remember_window(&self, state: WindowState) -> bool {
        self.store().save_window(state).is_ok()
    }

    pub fn color_scheme(&self) -> ColorScheme {
        self.store().load_color_scheme()
    }

    pub fn remember_color_scheme(&self, scheme: ColorScheme) -> bool {
        self.store().save_color_scheme(scheme).is_ok()
    }

    pub fn picker_memory(&self) -> PickerMemory {
        self.store().load_picker()
    }

    pub fn remember_glyph(&self, name: &str) -> bool {
        if !is_usable_name(name) {
            return false;
        }
        let mut memory = self.picker_memory();
        memory.recent.insert(0, name.to_owned());
        self.store().save_picker(&memory).is_ok()
    }

    pub fn set_favorite(&self, name: &str, favorite: bool) -> bool {
        if !is_usable_name(name) {
            return false;
        }
        let mut memory = self.picker_memory();
        if favorite {
            memory.favorites.insert(0, name.to_owned());
        } else {
            memory.favorites.retain(|item| item != name);
        }
        self.store().save_picker(&memory).is_ok()
    }

    pub fn styles(&self) -> Vec<Style> {
        self.store()
            .load_styles()
            .into_iter()
            .filter_map(|style| {
                Some(Style {
                    appearance: clean_appearance(&style.appearance)?,
                    name: style.name,
                })
            })
            .collect()
    }

    pub fn save_style(&self, name: &str, appearance: &Stored) -> Result<()> {
        let name = py_strip(name);
        if !is_style_name(name) {
            return Err(CusticonError::InvalidSettings(format!(
                "a style name has 1 to {MAX_STYLE_NAME} characters"
            )));
        }
        let appearance = clean_appearance(appearance)
            .ok_or_else(|| CusticonError::InvalidSettings("invalid appearance".to_owned()))?;
        let folded = glib::casefold(name);
        let mut styles = self.styles();
        styles.retain(|style| glib::casefold(&style.name) != folded);
        if styles.len() >= MAX_STYLES {
            return Err(CusticonError::InvalidSettings(format!(
                "at most {MAX_STYLES} styles can be saved"
            )));
        }
        styles.push(Style {
            name: name.to_owned(),
            appearance,
        });
        self.store().save_styles(&styles)
    }

    pub fn delete_style(&self, name: &str) -> Result<()> {
        let mut styles = self.styles();
        styles.retain(|style| style.name != name);
        self.store().save_styles(&styles)
    }

    pub fn export_styles(&self, path: &Path) -> Result<usize> {
        let styles = self.styles();
        write_export(path, &dump_styles(&styles)?)?;
        Ok(styles.len())
    }

    pub fn import_styles(&self, path: &Path) -> Result<(usize, usize)> {
        let data = read_icon_bytes(path).map_err(|_| not_a_styles_file())?;
        let document: Value = serde_json::from_slice(&data).map_err(|_| not_a_styles_file())?;
        let items = document.get("styles").and_then(Value::as_array);
        self.merge_styles(items.ok_or_else(not_a_styles_file)?)
    }

    fn merge_styles(&self, items: &[Value]) -> Result<(usize, usize)> {
        let mut merged: Vec<(glib::GString, Style)> = self
            .styles()
            .into_iter()
            .map(|style| (glib::casefold(&style.name), style))
            .collect();
        let mut imported = 0;
        for style in items.iter().filter_map(valid_style) {
            let folded = glib::casefold(&style.name);
            let present = merged.iter_mut().find(|(name, _)| *name == folded);
            if let Some((_, present)) = present {
                *present = style;
            } else if merged.len() < MAX_STYLES {
                merged.push((folded, style));
            } else {
                continue;
            }
            imported += 1;
        }
        if imported > 0 {
            let styles: Vec<Style> = merged.into_iter().map(|(_, style)| style).collect();
            self.store().save_styles(&styles)?;
        }
        Ok((imported, items.len() - imported))
    }

    pub fn export_backup(&self, path: &Path) -> Result<BackupSummary> {
        let entries = self.store().all()?;
        let styles = self.styles();
        let memory = self.picker_memory();
        let defaults = self.store().load_defaults();
        let data = backup::dump(
            crate::VERSION,
            entries.values(),
            &styles,
            defaults.as_ref(),
            &memory,
        )?;
        write_export(path, &data)?;
        let names = memory.recent.iter().chain(&memory.favorites);
        Ok(BackupSummary {
            folders: entries.len(),
            styles: styles.len(),
            pictograms: names.collect::<HashSet<_>>().len(),
        })
    }

    pub fn inspect_backup(&self, path: &Path) -> Result<usize> {
        Ok(backup::folder_items(&read_backup(path)?).count())
    }

    pub fn import_backup(&self, path: &Path) -> Result<RestoreReport> {
        let document = read_backup(path)?;
        let mut report = RestoreReport::default();
        for (folder, values) in backup::folder_items(&document) {
            if let Err(error) = self.restore_folder(folder, values, &mut report) {
                report.failed.record(folder.to_owned(), error);
            }
        }
        if let Some(styles) = document.get("styles").and_then(Value::as_array) {
            let before = self.styles().len();
            report.styles_rejected = self.merge_styles(styles)?.1;
            report.styles_added = self.styles().len().saturating_sub(before);
        }
        if let Some(defaults) = document.get("defaults").and_then(Value::as_object)
            && self.store().load_defaults().is_none()
            && let Some(cleaned) = clean_appearance(defaults).filter(|values| !values.is_empty())
        {
            let _ = self.store().save_defaults(&cleaned);
        }
        if let Some(picker) = document.get("picker").filter(|picker| picker.is_object()) {
            let mut memory = self.picker_memory();
            memory
                .recent
                .extend(stored_names(picker, "recent", MAX_RESTORED_NAMES));
            memory
                .favorites
                .extend(stored_names(picker, "favorites", MAX_RESTORED_NAMES));
            let _ = self.store().save_picker(&memory);
        }
        Ok(report)
    }

    fn restore_folder(
        &self,
        folder: &str,
        values: &Stored,
        report: &mut RestoreReport,
    ) -> Result<()> {
        let target = resolve(Path::new(folder), self.backend() != Backend::Directory)?;
        let key = target.to_string_lossy().into_owned();
        if !target.is_dir() {
            report.missing.push(key);
            return Ok(());
        }
        let existing = self.store().get(&key)?;
        if existing.is_some_and(|entry| self.status(&entry) == Status::IconChanged) {
            report.kept.push(key);
            return Ok(());
        }
        self.apply(&target, &Settings::from_stored(values)?)?;
        report.restored.push(key);
        Ok(())
    }
}

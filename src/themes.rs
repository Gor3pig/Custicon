use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use gio::glib;
use gio::prelude::*;
use gtk::{IconLookupFlags, IconPaintable, TextDirection};

use crate::environment::{self, Desktop};
use crate::error::{CusticonError, Result};
use crate::inifile::{Dialect, IniFile};
use crate::portal;
use crate::registry::Backend;

pub const DEFAULT_THEME: &str = "Adwaita";
pub const DEFAULT_ACCENT: &str = "#3584e4";
pub const SYMBOLIC_LIMIT: usize = 200;

const KDE_DEFAULT_THEME: &str = "breeze";
const SANDBOX_ICON_DIRS: [&str; 2] = ["/run/host/user-share/icons", "/run/host/share/icons"];
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const ICON_THEME_KEY: &str = "icon-theme";
const SYMBOLIC_SUFFIX: &str = "-symbolic";
const LOOKUP_SIZE: i32 = 128;
const GLYPH_LOOKUP_SIZE: i32 = 16;

pub fn host_icon_dirs() -> Vec<PathBuf> {
    if environment::in_sandbox() {
        return SANDBOX_ICON_DIRS.map(PathBuf::from).to_vec();
    }
    let mut dirs = vec![
        glib::user_data_dir().join("icons"),
        glib::home_dir().join(".icons"),
    ];
    dirs.extend(glib::system_data_dirs().iter().map(|dir| dir.join("icons")));
    dirs.retain(|dir| dir.is_dir());
    dirs
}

pub fn configured_theme(file: &Path, section: &str, key: &str) -> Option<String> {
    IniFile::read(file, Dialect::Desktop)?
        .get(section, key)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

fn settings_icon_theme() -> Option<String> {
    gio::SettingsSchemaSource::default()?.lookup(INTERFACE_SCHEMA, true)?;
    let name = gio::Settings::new(INTERFACE_SCHEMA).string(ICON_THEME_KEY);
    Some(name.into())
}

pub fn active_icon_theme(desktop: &Desktop) -> String {
    let home = glib::home_dir();
    if desktop.is_kde() {
        return portal::kde_icon_theme()
            .or_else(|| configured_theme(&home.join(".config/kdeglobals"), "Icons", "Theme"))
            .unwrap_or_else(|| KDE_DEFAULT_THEME.to_owned());
    }
    let configured = (desktop.is_named("LXQT") && desktop.backend() == Backend::Directory)
        .then(|| {
            configured_theme(
                &home.join(".config/lxqt/lxqt.conf"),
                "General",
                "icon_theme",
            )
        })
        .flatten();
    configured
        .or_else(|| portal::icon_theme().filter(|name| !name.is_empty()))
        .or_else(|| settings_icon_theme().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| DEFAULT_THEME.to_owned())
}

pub fn system_accent_color() -> String {
    portal::accent_color().unwrap_or_else(|| DEFAULT_ACCENT.to_owned())
}

#[derive(Debug, Clone)]
pub struct IconTheme {
    name: String,
    theme: gtk::IconTheme,
}

impl IconTheme {
    pub fn new(name: &str, search_dirs: &[PathBuf]) -> Result<Self> {
        if !gtk::is_initialized_main_thread() {
            gtk::init().map_err(|_| {
                CusticonError::IconNotFound("no display to read the icon theme".to_owned())
            })?;
        }
        let theme = gtk::IconTheme::new();
        let dirs: Vec<&Path> = search_dirs.iter().map(PathBuf::as_path).collect();
        theme.set_search_path(&dirs);
        theme.set_theme_name(Some(name));
        Ok(Self {
            name: name.to_owned(),
            theme,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn paintable(&self, icon_name: &str, size: i32, scale: i32) -> Result<IconPaintable> {
        if !self.theme.has_icon(icon_name) {
            return Err(self.missing(icon_name, "not found"));
        }
        Ok(self.theme.lookup_icon(
            icon_name,
            &[],
            size,
            scale,
            TextDirection::None,
            IconLookupFlags::empty(),
        ))
    }

    fn missing(&self, icon_name: &str, problem: &str) -> CusticonError {
        CusticonError::IconNotFound(format!("{icon_name} {problem} in theme {}", self.name))
    }

    fn find(&self, icon_name: &str, size: i32) -> Result<PathBuf> {
        self.paintable(icon_name, size, 1)?
            .file()
            .and_then(|file| file.path())
            .ok_or_else(|| self.missing(icon_name, "has no file"))
    }

    pub fn folder_file(&self) -> Result<PathBuf> {
        self.find("folder", LOOKUP_SIZE)
    }

    pub fn glyph_file(&self, icon_name: &str) -> Result<PathBuf> {
        self.find(icon_name, GLYPH_LOOKUP_SIZE)
    }

    pub fn symbolic_names(&self, query: &str, limit: usize) -> Vec<String> {
        let needle = query.trim().to_lowercase();
        let names: BTreeSet<String> = self
            .theme
            .icon_names()
            .into_iter()
            .map(String::from)
            .filter(|name| name.ends_with(SYMBOLIC_SUFFIX))
            .filter(|name| name.to_lowercase().contains(&needle))
            .collect();
        names
            .into_iter()
            .filter(|name| self.glyph_file(name).is_ok())
            .take(limit)
            .collect()
    }
}

#[derive(Debug, Default)]
pub struct ThemeCache {
    search_dirs: Option<Vec<PathBuf>>,
    themes: RefCell<HashMap<String, IconTheme>>,
}

impl ThemeCache {
    pub fn new(search_dirs: Option<Vec<PathBuf>>) -> Self {
        Self {
            search_dirs,
            themes: RefCell::default(),
        }
    }

    pub fn get(&self, name: &str) -> Result<IconTheme> {
        if let Some(theme) = self.themes.borrow().get(name) {
            return Ok(theme.clone());
        }
        let theme = match &self.search_dirs {
            Some(dirs) => IconTheme::new(name, dirs)?,
            None => IconTheme::new(name, &host_icon_dirs())?,
        };
        self.themes
            .borrow_mut()
            .insert(name.to_owned(), theme.clone());
        Ok(theme)
    }

    pub fn clear(&self) {
        self.themes.borrow_mut().clear();
    }
}

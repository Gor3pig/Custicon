use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use gio::glib;

use crate::inifile::{Dialect, IniFile};
use crate::portal;
use crate::registry::Backend;

pub const FLATPAK_COMMAND: &str =
    "flatpak override --user --filesystem=home io.github.gor3pig.Custicon";

const FLATPAK_INFO: &str = "/.flatpak-info";
const OWN_DATA_VARIABLE: &str = "CUSTICON_DATA_HOME";
const DATA_VARIABLE: &str = "XDG_DATA_HOME";
const HOST_DATA_VARIABLE: &str = "HOST_XDG_DATA_HOME";
const DESKTOP_VARIABLE: &str = "XDG_CURRENT_DESKTOP";
const LAUNCH_VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
const INITIAL_ENVIRONMENT: &str = "/proc/self/environ";
const APP_DATA_FOLDER: &str = ".var";
const DIRECTORY_MIME_TYPE: &str = "inode/directory";
const MIME_FILES: [&str; 2] = [
    ".config/mimeapps.list",
    ".local/share/applications/mimeapps.list",
];
const GVFS_DESKTOPS: [&str; 6] = ["GNOME", "UNITY", "BUDGIE", "CINNAMON", "X-CINNAMON", "MATE"];
const DIRECTORY_DESKTOPS: [&str; 2] = ["KDE", "LXQT"];
const UNSUPPORTED_DESKTOPS: [&str; 3] = ["XFCE", "LXDE", "COSMIC"];
const FILE_MANAGERS: [(&str, &str); 12] = [
    ("KDE", "Dolphin"),
    ("GNOME", "Nautilus"),
    ("BUDGIE", "Nautilus"),
    ("UNITY", "Nautilus"),
    ("X-CINNAMON", "Nemo"),
    ("CINNAMON", "Nemo"),
    ("MATE", "Caja"),
    ("XFCE", "Thunar"),
    ("LXQT", "PCManFM-Qt"),
    ("LXDE", "PCManFM"),
    ("COSMIC", "COSMIC Files"),
    ("PANTHEON", "Files"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileManager {
    pub name: &'static str,
    pub backend: Backend,
}

pub fn in_sandbox() -> bool {
    Path::new(FLATPAK_INFO).exists()
}

pub fn host_data_home() -> PathBuf {
    env::var_os(HOST_DATA_VARIABLE)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/share"))
}

pub fn data_home() -> PathBuf {
    env::var_os(OWN_DATA_VARIABLE).map_or_else(glib::user_data_dir, PathBuf::from)
}

pub fn host_metadata_variables() -> Option<[(&'static str, PathBuf); 2]> {
    if !in_sandbox() || env::var_os(OWN_DATA_VARIABLE).is_some() {
        return None;
    }
    Some([
        (OWN_DATA_VARIABLE, glib::user_data_dir()),
        (DATA_VARIABLE, host_data_home()),
    ])
}

pub fn launch_variables_in(environment: &[u8]) -> Vec<(&'static str, OsString)> {
    LAUNCH_VARIABLES
        .into_iter()
        .filter_map(|name| {
            let value = environment.split(|byte| *byte == 0).find_map(|entry| {
                entry
                    .strip_prefix(name.as_bytes())
                    .and_then(|rest| rest.strip_prefix(b"="))
            })?;
            (!value.is_empty()).then(|| (name, OsStr::from_bytes(value).to_os_string()))
        })
        .collect()
}

pub fn launch_variables() -> Vec<(&'static str, OsString)> {
    fs::read(INITIAL_ENVIRONMENT)
        .map(|environment| launch_variables_in(&environment))
        .unwrap_or_default()
}

fn known_file_manager(desktop_file: &str) -> Option<FileManager> {
    let (name, backend) = match desktop_file {
        "org.kde.dolphin.desktop" => ("Dolphin", Backend::Directory),
        "pcmanfm-qt.desktop" => ("PCManFM-Qt", Backend::Directory),
        "org.gnome.nautilus.desktop" => ("Nautilus", Backend::Gvfs),
        "nemo.desktop" => ("Nemo", Backend::Gvfs),
        "caja.desktop" | "caja-browser.desktop" => ("Caja", Backend::Gvfs),
        _ => return None,
    };
    Some(FileManager { name, backend })
}

pub fn default_file_manager(home: &Path) -> Option<FileManager> {
    let first = MIME_FILES.iter().find_map(|path| {
        let file = IniFile::read(&home.join(path), Dialect::DesktopAnyCase)?;
        file.get("Default Applications", DIRECTORY_MIME_TYPE)?
            .split(';')
            .map(|name| name.trim().to_lowercase())
            .find(|name| !name.is_empty())
    })?;
    known_file_manager(&first)
}

#[derive(Debug, Clone, Default)]
pub struct Desktop {
    names: Vec<String>,
    kde_portal: OnceLock<bool>,
    file_manager: OnceLock<Option<FileManager>>,
}

impl Desktop {
    pub fn current() -> Self {
        Self::new(&env::var(DESKTOP_VARIABLE).unwrap_or_default())
    }

    pub fn new(names: &str) -> Self {
        Self {
            names: names
                .split(':')
                .map(|name| name.trim().to_uppercase())
                .filter(|name| !name.is_empty())
                .collect(),
            ..Self::default()
        }
    }

    pub fn with_known(names: &str, kde_portal: bool, file_manager: Option<FileManager>) -> Self {
        Self {
            kde_portal: kde_portal.into(),
            file_manager: file_manager.into(),
            ..Self::new(names)
        }
    }

    pub fn is_named(&self, name: &str) -> bool {
        self.names.iter().any(|present| present == name)
    }

    fn is_any(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.is_named(name))
    }

    fn default_file_manager(&self) -> Option<FileManager> {
        *self
            .file_manager
            .get_or_init(|| default_file_manager(&glib::home_dir()))
    }

    pub fn is_kde(&self) -> bool {
        if self.names.is_empty() {
            return *self.kde_portal.get_or_init(portal::has_kde);
        }
        self.is_named("KDE") && !self.is_any(&GVFS_DESKTOPS)
    }

    pub fn backend(&self) -> Backend {
        if self.is_any(&GVFS_DESKTOPS) {
            return Backend::Gvfs;
        }
        if self.is_any(&DIRECTORY_DESKTOPS) || self.is_kde() {
            return Backend::Directory;
        }
        self.default_file_manager()
            .map_or(Backend::Gvfs, |found| found.backend)
    }

    pub fn file_manager_name(&self) -> Option<&'static str> {
        if self.names.is_empty() && self.is_kde() {
            return Some("Dolphin");
        }
        if !self.is_any(&GVFS_DESKTOPS)
            && !self.is_any(&DIRECTORY_DESKTOPS)
            && let Some(found) = self.default_file_manager()
        {
            return Some(found.name);
        }
        FILE_MANAGERS
            .iter()
            .find(|(desktop, _)| self.is_named(desktop))
            .map(|(_, manager)| *manager)
    }

    pub fn unsupported_file_manager(&self) -> Option<&'static str> {
        let is_supported = self.is_any(&GVFS_DESKTOPS)
            || self.is_any(&DIRECTORY_DESKTOPS)
            || !self.is_any(&UNSUPPORTED_DESKTOPS)
            || self.default_file_manager().is_some();
        if is_supported {
            return None;
        }
        self.file_manager_name()
    }
}

fn same_folder(first: &Path, second: &Path) -> bool {
    normalized(first) == normalized(second)
}

fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            result.pop();
        } else {
            result.push(component);
        }
    }
    result
}

fn grants_home(entry: &str, home: &Path, writable: bool) -> bool {
    let entry = entry.trim();
    let (name, mode) = entry.split_once(':').unwrap_or((entry, ""));
    if writable && mode == "ro" {
        return false;
    }
    matches!(name, "home" | "host" | "~")
        || (!name.is_empty() && same_folder(Path::new(name), home))
}

fn is_real_home(home: &Path) -> bool {
    home.read_dir().is_ok_and(|items| {
        items
            .flatten()
            .map(|item| item.file_name())
            .any(|name| name.as_encoded_bytes().starts_with(b".") && name != APP_DATA_FOLDER)
    })
}

pub fn home_access(backend: Backend) -> bool {
    !in_sandbox() || grants_home_access(Path::new(FLATPAK_INFO), &glib::home_dir(), backend)
}

pub fn grants_home_access(info: &Path, home: &Path, backend: Backend) -> bool {
    let Some(file) = IniFile::read(info, Dialect::Flatpak) else {
        return true;
    };
    let entries = file.get("Context", "filesystems").unwrap_or_default();
    let grants = |writable| entries.split(';').any(|e| grants_home(e, home, writable));
    let writable = backend == Backend::Directory;
    if grants(writable) {
        return true;
    }
    if writable && grants(false) {
        return false;
    }
    is_real_home(home)
}

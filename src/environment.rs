use std::env;
use std::path::{Path, PathBuf};

use gio::glib;

const FLATPAK_INFO: &str = "/.flatpak-info";
const HOST_DATA_VARIABLE: &str = "HOST_XDG_DATA_HOME";

pub fn in_sandbox() -> bool {
    Path::new(FLATPAK_INFO).exists()
}

pub fn host_data_home() -> PathBuf {
    env::var_os(HOST_DATA_VARIABLE)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local/share"))
}

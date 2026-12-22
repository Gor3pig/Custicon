#![allow(dead_code)]

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use custicon::registry::Backend;
use custicon::service::{Service, Surroundings};
use custicon::store::Store;
use gio::glib;

pub const PLAIN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><path d=\"M0 0h16v16H0z\"/></svg>";

pub struct Workspace(pub PathBuf);

impl Workspace {
    pub fn new(label: &str) -> std::io::Result<Self> {
        let name = format!("custicon-service-{label}-{}", std::process::id());
        let root = glib::user_cache_dir().join(name);
        let theme = root.join("themes/Blue");
        fs::create_dir_all(theme.join("scalable/places"))?;
        fs::create_dir_all(root.join("folders"))?;
        fs::write(
            theme.join("index.theme"),
            "[Icon Theme]\nName=Blue\nDirectories=scalable/places\n\n[scalable/places]\nSize=128\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n",
        )?;
        for name in ["folder", "star-symbolic", "heart-symbolic"] {
            fs::write(theme.join(format!("scalable/places/{name}.svg")), PLAIN)?;
        }
        fs::write(
            theme.join("scalable/places/heart-symbolic.svg"),
            PLAIN.replace("16v16H0", "9v9H0"),
        )?;
        Ok(Self(root))
    }

    pub fn service(&self, backend: Backend) -> Service {
        let around = Surroundings {
            theme_name: Box::new(|| "Blue".to_owned()),
            accent_color: Box::new(|| "#3584e4".to_owned()),
            search_dirs: Some(vec![self.0.join("themes")]),
            backend,
            icon_sets: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon"),
        };
        Service::new(Store::new(self.0.join("data")), around)
    }

    pub fn folder(&self, name: &str) -> std::io::Result<PathBuf> {
        let folder = self.0.join("folders").join(name);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("note.txt"), "keep me")?;
        Ok(folder)
    }

    pub fn icons(&self) -> usize {
        let items = ["icons", "glyphs"].map(|name| fs::read_dir(self.0.join("data").join(name)));
        items.into_iter().flatten().flatten().count()
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for name in ["data", "folders/docs", "folders/moved"] {
            let _ = fs::set_permissions(self.0.join(name), Permissions::from_mode(0o700));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

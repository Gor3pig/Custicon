use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

use crate::color::format_hex;
use crate::compose::colored_svg;
use crate::error::Result;
use crate::input::read_icon_bytes;
use crate::ui::textures::texture_from_bytes;

const RENDER_SCALE: f64 = 2.0;
const CACHE_LIMIT: usize = 4096;
const LIGHT_FOREGROUND: &str = "#2e3436";
const DARK_FOREGROUND: &str = "#eeeeec";

type Key = (PathBuf, String, u16);

#[derive(Default)]
struct Cache {
    textures: HashMap<Key, (gdk::Texture, u64)>,
    clock: u64,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

impl Cache {
    fn get(&mut self, key: &Key) -> Option<gdk::Texture> {
        self.clock += 1;
        let (texture, used) = self.textures.get_mut(key)?;
        *used = self.clock;
        Some(texture.clone())
    }

    fn insert(&mut self, key: Key, texture: gdk::Texture) {
        if self.textures.len() >= CACHE_LIMIT {
            let oldest = self.textures.iter().min_by_key(|(_, (_, used))| *used);
            if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
                self.textures.remove(&oldest);
            }
        }
        self.textures.insert(key, (texture, self.clock));
    }
}

pub fn clear_cache() {
    CACHE.with_borrow_mut(|cache| cache.textures.clear());
}

pub fn hex_of(color: &gdk::RGBA) -> String {
    let channels = (color.red(), color.green(), color.blue());
    format_hex((
        f64::from(channels.0),
        f64::from(channels.1),
        f64::from(channels.2),
    ))
}

fn default_foreground() -> &'static str {
    if adw::StyleManager::default().is_dark() {
        DARK_FOREGROUND
    } else {
        LIGHT_FOREGROUND
    }
}

fn render(path: &Path, color: &str, pixels: u16) -> Result<gdk::Texture> {
    let key = (path.to_path_buf(), color.to_owned(), pixels);
    if let Some(texture) = CACHE.with_borrow_mut(|cache| cache.get(&key)) {
        return Ok(texture);
    }
    let texture = texture_from_bytes(&colored_svg(&read_icon_bytes(path)?, color)?, pixels)?;
    CACHE.with_borrow_mut(|cache| cache.insert(key, texture.clone()));
    Ok(texture)
}

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Debug, Default)]
    pub struct SymbolicSvg {
        pub path: RefCell<PathBuf>,
        pub size: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SymbolicSvg {
        const NAME: &'static str = "CusticonSymbolicSvg";
        type Type = super::SymbolicSvg;
        type Interfaces = (gdk::Paintable, gtk::SymbolicPaintable);
    }

    impl ObjectImpl for SymbolicSvg {}

    impl PaintableImpl for SymbolicSvg {
        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
        }

        fn intrinsic_width(&self) -> i32 {
            self.size.get()
        }

        fn intrinsic_height(&self) -> i32 {
            self.size.get()
        }

        fn intrinsic_aspect_ratio(&self) -> f64 {
            1.0
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            self.draw(snapshot, width, height, default_foreground(), 1.0);
        }
    }

    impl SymbolicPaintableImpl for SymbolicSvg {
        fn snapshot_symbolic(
            &self,
            snapshot: &gdk::Snapshot,
            width: f64,
            height: f64,
            colors: &[gdk::RGBA],
        ) {
            match colors.first() {
                Some(color) => {
                    let opacity = f64::from(color.alpha());
                    self.draw(snapshot, width, height, &hex_of(color), opacity);
                }
                None => self.draw(snapshot, width, height, default_foreground(), 1.0),
            }
        }
    }

    impl SymbolicSvg {
        fn draw(&self, snapshot: &gdk::Snapshot, width: f64, height: f64, color: &str, alpha: f64) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            let pixels = (width.max(height) * RENDER_SCALE)
                .round_ties_even()
                .max(1.0) as u16;
            let Ok(texture) = render(&self.path.borrow(), color, pixels) else {
                return;
            };
            let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
            if alpha < 1.0 {
                snapshot.push_opacity(alpha);
            }
            snapshot.append_texture(&texture, &area);
            if alpha < 1.0 {
                snapshot.pop();
            }
        }
    }
}

glib::wrapper! {
    pub struct SymbolicSvg(ObjectSubclass<imp::SymbolicSvg>)
        @implements gdk::Paintable, gtk::SymbolicPaintable;
}

impl SymbolicSvg {
    pub fn new(path: &Path, size: i32) -> Self {
        let paintable: Self = glib::Object::new();
        paintable.imp().path.replace(path.to_path_buf());
        paintable.imp().size.set(size);
        paintable
    }
}

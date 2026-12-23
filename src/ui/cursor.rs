use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

use crate::input::read_icon_bytes;
use crate::themes::{DEFAULT_THEME, host_icon_dirs};

const MAGIC: &[u8] = b"Xcur";
const IMAGE_KIND: u32 = 0xfffd_0002;
const ENTRY_LENGTH: usize = 12;
const MAX_ENTRIES: usize = 4096;
const MAX_SIDE: u32 = 512;
const DEFAULT_SIZE: i32 = 24;
const HAND_NAMES: [&str; 2] = ["grabbing", "closedhand"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub pixels: Vec<u8>,
}

fn number_at(data: &[u8], position: usize) -> Option<u32> {
    let bytes = data.get(position..position.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn index_at(data: &[u8], position: usize) -> Option<usize> {
    usize::try_from(number_at(data, position)?).ok()
}

fn image_at(data: &[u8], start: usize) -> Option<CursorImage> {
    let field = |index: usize| number_at(data, start.checked_add(index * 4)?);
    let (width, height, hot_x, hot_y) = (field(4)?, field(5)?, field(6)?, field(7)?);
    let is_sound = field(1)? == IMAGE_KIND
        && (1..=MAX_SIDE).contains(&width)
        && (1..=MAX_SIDE).contains(&height)
        && hot_x <= width
        && hot_y <= height;
    if !is_sound {
        return None;
    }
    let first = start.checked_add(index_at(data, start)?)?;
    let length = usize::try_from(width.checked_mul(height)?.checked_mul(4)?).ok()?;
    let pixels = data.get(first..first.checked_add(length)?)?.to_vec();
    Some(CursorImage {
        width,
        height,
        hot_x,
        hot_y,
        pixels,
    })
}

pub fn cursor_image(data: &[u8], wanted: u32) -> Option<CursorImage> {
    if !data.starts_with(MAGIC) {
        return None;
    }
    let header = index_at(data, 4)?;
    let count = index_at(data, 12)?.min(MAX_ENTRIES);
    let entries = (0..count).map_while(|index| {
        let entry = header.checked_add(index * ENTRY_LENGTH)?;
        let kind = number_at(data, entry)?;
        let size = number_at(data, entry + 4)?;
        Some((kind, size, index_at(data, entry + 8)?))
    });
    let (_, _, start) = entries
        .filter(|(kind, _, _)| *kind == IMAGE_KIND)
        .min_by_key(|(_, size, _)| size.abs_diff(wanted))?;
    image_at(data, start)
}

pub fn cursor_dirs() -> Vec<PathBuf> {
    let mut dirs = host_icon_dirs();
    let system = glib::system_data_dirs();
    dirs.extend(system.iter().map(|dir| dir.join("icons")));
    dirs
}

pub fn hand_image(dirs: &[PathBuf], theme: &str, wanted: u32) -> Option<CursorImage> {
    let themes = [theme, DEFAULT_THEME].into_iter();
    let folders = themes
        .filter(|theme| Path::new(theme).file_name() == Some(theme.as_ref()))
        .flat_map(|theme| dirs.iter().map(move |dir| dir.join(theme).join("cursors")));
    let mut files = folders.flat_map(|folder| HAND_NAMES.map(|name| folder.join(name)));
    files.find_map(|file| cursor_image(&read_icon_bytes(&file).ok()?, wanted))
}

#[derive(Debug, Clone)]
struct Drawing {
    texture: gdk::Texture,
    size: (f64, f64),
    hot: (f64, f64),
}

fn drawing(image: CursorImage, scale: f64) -> Option<Drawing> {
    let width = i32::try_from(image.width).ok()?;
    let height = i32::try_from(image.height).ok()?;
    let stride = usize::try_from(image.width).ok()? * 4;
    let logical = |pixels: u32| f64::from(pixels) / scale;
    Some(Drawing {
        size: (logical(image.width), logical(image.height)),
        hot: (logical(image.hot_x), logical(image.hot_y)),
        texture: gdk::MemoryTexture::new(
            width,
            height,
            gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &glib::Bytes::from_owned(image.pixels),
            stride,
        )
        .upcast(),
    })
}

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Debug, Default)]
    pub struct Hand {
        pub(super) drawing: RefCell<Option<Drawing>>,
        pub(super) position: Cell<Option<(f64, f64)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Hand {
        const NAME: &'static str = "CusticonHand";
        type Type = super::Hand;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Hand {}

    impl WidgetImpl for Hand {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let drawing = self.drawing.borrow();
            let (Some(drawing), Some((x, y))) = (drawing.as_ref(), self.position.get()) else {
                return;
            };
            let area = graphene::Rect::new(
                (x - drawing.hot.0) as f32,
                (y - drawing.hot.1) as f32,
                drawing.size.0 as f32,
                drawing.size.1 as f32,
            );
            snapshot.append_texture(&drawing.texture, &area);
        }
    }
}

glib::wrapper! {
    pub struct Hand(ObjectSubclass<imp::Hand>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Hand {
    fn default() -> Self {
        glib::Object::builder()
            .property("can-target", false)
            .property("can-focus", false)
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("overflow", gtk::Overflow::Hidden)
            .build()
    }
}

impl Hand {
    pub fn prepare(&self, dirs: &[PathBuf]) {
        let settings = gtk::Settings::default();
        let theme = settings
            .as_ref()
            .and_then(gtk::Settings::gtk_cursor_theme_name);
        let size = settings.map_or(0, |settings| settings.gtk_cursor_theme_size());
        let size = if size > 0 { size } else { DEFAULT_SIZE };
        let scale = self.pixel_scale();
        let wanted = (f64::from(size) * scale).round() as u32;
        let image = hand_image(dirs, theme.as_deref().unwrap_or(DEFAULT_THEME), wanted);
        let drawing = image.and_then(|image| drawing(image, scale));
        self.imp().drawing.replace(drawing);
    }

    pub fn pixel_scale(&self) -> f64 {
        let surface = self.native().and_then(|native| native.surface());
        surface.map_or(1.0, |surface| surface.scale().max(1.0))
    }

    pub fn position(&self) -> Option<(f64, f64)> {
        self.imp().position.get()
    }

    pub fn place(&self, position: Option<(f64, f64)>) -> bool {
        let is_inside = |(x, y): &(f64, f64)| {
            (0.0..f64::from(self.width())).contains(x)
                && (0.0..f64::from(self.height())).contains(y)
        };
        let has_drawing = self.imp().drawing.borrow().is_some();
        let shown = position.filter(|position| has_drawing && is_inside(position));
        if self.imp().position.replace(shown) != shown {
            self.queue_draw();
        }
        shown.is_some()
    }
}

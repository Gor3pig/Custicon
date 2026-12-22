use std::path::PathBuf;

use serde_json::Value;

use crate::color::is_hex_color;
use crate::compose::{
    BADGE_CORNERS, BADGE_DEFAULT_COLOR, BADGE_DEFAULT_SIZE, BADGE_MAX_SIZE, BADGE_MIN_SIZE,
};
use crate::registry::{Entry, Settings as Stored};
use crate::settings::{MAX_OFFSET, MAX_SIZE, MIN_SIZE, Settings};

pub const DEFAULT_COLOR: &str = "#3584e4";
pub const DEFAULT_FOLDER_TINT: &str = "#e5a50a";
pub const DEFAULT_BADGE_GLYPH: &str = "phosphor:check";

const DEFAULT_CORNER: &str = "br";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorMode {
    #[default]
    Base,
    Accent,
    Custom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub folder: PathBuf,
    pub glyph_name: Option<String>,
    pub glyph_file: Option<String>,
    pub glyph_text: Option<String>,
    pub glyph_copy: Option<String>,
    pub tint: bool,
    pub color_mode: ColorMode,
    pub color: String,
    pub size: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub folder_tint_mode: ColorMode,
    pub folder_tint: String,
    pub badge_on: bool,
    pub badge_glyph: Option<String>,
    pub badge_color: String,
    pub badge_corner: String,
    pub badge_size: f64,
}

struct Reader<'a>(&'a Stored);

impl Reader<'_> {
    fn text(&self, name: &str) -> Option<String> {
        let text = self.0.get(name)?.as_str()?;
        (!text.is_empty() && !text.contains('\0')).then(|| text.to_owned())
    }

    fn color(&self, name: &str) -> Option<String> {
        self.text(name).filter(|color| is_hex_color(color))
    }

    fn is_on(&self, name: &str) -> bool {
        self.0.get(name) == Some(&Value::Bool(true))
    }

    fn number(&self, name: &str, lower: f64, upper: f64, default: f64) -> f64 {
        let number = self.0.get(name).and_then(Value::as_f64);
        number.map_or(default, |value| value.clamp(lower, upper))
    }
}

fn mode_of(accent: bool, color: Option<&String>) -> ColorMode {
    match color {
        _ if accent => ColorMode::Accent,
        Some(_) => ColorMode::Custom,
        None => ColorMode::Base,
    }
}

impl Draft {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            glyph_name: None,
            glyph_file: None,
            glyph_text: None,
            glyph_copy: None,
            tint: true,
            color_mode: ColorMode::Base,
            color: DEFAULT_COLOR.to_owned(),
            size: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            folder_tint_mode: ColorMode::Base,
            folder_tint: DEFAULT_FOLDER_TINT.to_owned(),
            badge_on: false,
            badge_glyph: None,
            badge_color: BADGE_DEFAULT_COLOR.to_owned(),
            badge_corner: DEFAULT_CORNER.to_owned(),
            badge_size: BADGE_DEFAULT_SIZE,
        }
    }

    pub fn from_entry(entry: &Entry) -> Self {
        let stored = Reader(&entry.settings);
        let glyph_name = stored.text("glyph_name");
        let has_name = glyph_name.is_some();
        let glyph_file = stored.text("glyph_file").filter(|_| !has_name);
        let has_file = glyph_file.is_some();
        let color = stored.color("color");
        let folder_tint = stored.color("folder_tint");
        let badge_glyph = stored.text("badge_glyph");
        let defaults = Self::new(&entry.folder);
        Self {
            glyph_text: stored.text("glyph_text").filter(|_| !has_name && !has_file),
            glyph_copy: stored.text("glyph_copy").filter(|_| has_name),
            glyph_name,
            glyph_file,
            tint: entry.settings.get("tint") != Some(&Value::Bool(false)),
            color_mode: mode_of(stored.is_on("accent") && color.is_none(), color.as_ref()),
            color: color
                .or_else(|| Some(entry.color.clone()).filter(|color| is_hex_color(color)))
                .unwrap_or(defaults.color),
            size: stored.number("size", MIN_SIZE, MAX_SIZE, 1.0),
            offset_x: stored.number("offset_x", -MAX_OFFSET, MAX_OFFSET, 0.0),
            offset_y: stored.number("offset_y", -MAX_OFFSET, MAX_OFFSET, 0.0),
            folder_tint_mode: mode_of(stored.is_on("folder_tint_accent"), folder_tint.as_ref()),
            folder_tint: folder_tint.unwrap_or(defaults.folder_tint),
            badge_on: badge_glyph.is_some(),
            badge_glyph,
            badge_color: stored.color("badge_color").unwrap_or(defaults.badge_color),
            badge_corner: stored
                .text("badge_corner")
                .filter(|corner| BADGE_CORNERS.contains(&corner.as_str()))
                .unwrap_or(defaults.badge_corner),
            badge_size: stored.number(
                "badge_size",
                BADGE_MIN_SIZE,
                BADGE_MAX_SIZE,
                BADGE_DEFAULT_SIZE,
            ),
            folder: defaults.folder,
        }
    }

    pub fn badge_active(&self) -> bool {
        self.badge_on
            && self
                .badge_glyph
                .as_ref()
                .is_some_and(|name| !name.is_empty())
    }

    pub fn has_glyph(&self) -> bool {
        let sources = [&self.glyph_name, &self.glyph_file, &self.glyph_text];
        sources.into_iter().flatten().any(|text| !text.is_empty())
    }

    pub fn is_ready(&self) -> bool {
        self.has_glyph() || self.badge_active()
    }

    pub fn without_glyph(&self) -> Self {
        Self {
            glyph_name: None,
            glyph_file: None,
            glyph_text: None,
            ..self.clone()
        }
    }

    pub fn with_glyph_name(&self, name: &str) -> Self {
        Self {
            glyph_name: Some(name.to_owned()),
            glyph_copy: None,
            ..self.without_glyph()
        }
    }

    pub fn with_glyph_file(&self, path: &str) -> Self {
        Self {
            glyph_file: Some(path.to_owned()),
            glyph_copy: None,
            ..self.without_glyph()
        }
    }

    pub fn with_glyph_text(&self, text: &str) -> Self {
        Self {
            glyph_text: Some(text.to_owned()).filter(|text| !text.is_empty()),
            glyph_copy: None,
            ..self.without_glyph()
        }
    }

    pub fn with_appearance(&self, values: &Stored) -> Self {
        let mut draft = self.clone();
        let stored = Reader(values);
        let number = |name| values.get(name).and_then(Value::as_f64);
        draft.size = number("size").unwrap_or(draft.size);
        draft.offset_x = number("offset_x").unwrap_or(draft.offset_x);
        draft.offset_y = number("offset_y").unwrap_or(draft.offset_y);
        draft.tint = values
            .get("tint")
            .and_then(Value::as_bool)
            .unwrap_or(draft.tint);
        if values.contains_key("color") || values.contains_key("accent") {
            let color = stored.color("color");
            draft.color_mode = mode_of(stored.is_on("accent"), color.as_ref());
            if draft.color_mode == ColorMode::Custom {
                draft.color = color.unwrap_or(draft.color);
            }
        }
        if values.contains_key("folder_tint") || values.contains_key("folder_tint_accent") {
            let tint = stored.color("folder_tint");
            draft.folder_tint_mode = mode_of(stored.is_on("folder_tint_accent"), tint.as_ref());
            if draft.folder_tint_mode == ColorMode::Custom {
                draft.folder_tint = tint.unwrap_or(draft.folder_tint);
            }
        }
        draft
    }

    pub fn with_default_appearance(&self) -> Self {
        Self {
            color_mode: ColorMode::Base,
            size: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            folder_tint_mode: ColorMode::Base,
            ..self.clone()
        }
    }

    pub fn has_default_appearance(&self) -> bool {
        *self == self.with_default_appearance()
    }

    pub fn to_settings(&self) -> Settings {
        let custom = |mode, color: &String| (mode == ColorMode::Custom).then(|| color.clone());
        let mut settings = Settings {
            glyph_name: self.glyph_name.clone(),
            glyph_file: self.glyph_file.clone(),
            glyph_text: self.glyph_text.clone(),
            glyph_copy: self.glyph_copy.clone().filter(|_| {
                self.glyph_name
                    .as_ref()
                    .is_some_and(|name| !name.is_empty())
            }),
            color: custom(self.color_mode, &self.color),
            accent: self.color_mode == ColorMode::Accent,
            size: self.size,
            offset_x: self.offset_x,
            offset_y: self.offset_y,
            tint: self.tint,
            folder_tint: custom(self.folder_tint_mode, &self.folder_tint),
            folder_tint_accent: self.folder_tint_mode == ColorMode::Accent,
            ..Settings::default()
        };
        if self.badge_active() {
            settings.badge_glyph = self.badge_glyph.clone();
            settings.badge_color = Some(self.badge_color.clone());
            settings.badge_corner = self.badge_corner.clone();
            settings.badge_size = self.badge_size;
        }
        settings
    }

    pub fn appearance(&self) -> Stored {
        self.to_settings().appearance()
    }
}

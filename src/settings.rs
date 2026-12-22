use serde_json::{Map, Value, json};

use crate::color::is_hex_color;
use crate::compose::{
    BADGE_CORNERS, BADGE_DEFAULT_SIZE, BADGE_MAX_SIZE, BADGE_MIN_SIZE, python_float_text,
};
use crate::error::{CusticonError, Result};
use crate::numfmt::python_repr;
use crate::registry::Settings as Stored;
use crate::store::is_glyph_name;
use crate::textglyph::MAX_CHARACTERS;

pub const MIN_SIZE: f64 = 0.2;
pub const MAX_SIZE: f64 = 3.0;
pub const MAX_OFFSET: f64 = 0.5;

pub const APPEARANCE_FIELDS: [&str; 8] = [
    "color",
    "accent",
    "size",
    "offset_x",
    "offset_y",
    "tint",
    "folder_tint",
    "folder_tint_accent",
];

const DEFAULT_CORNER: &str = "br";

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub glyph_name: Option<String>,
    pub glyph_file: Option<String>,
    pub glyph_text: Option<String>,
    pub color: Option<String>,
    pub size: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub tint: bool,
    pub accent: bool,
    pub glyph_copy: Option<String>,
    pub folder_tint: Option<String>,
    pub folder_tint_accent: bool,
    pub glyph_revision: Option<i64>,
    pub badge_glyph: Option<String>,
    pub badge_color: Option<String>,
    pub badge_corner: String,
    pub badge_size: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph<'a> {
    None,
    Name(&'a str),
    File(&'a str),
    Text(&'a str),
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            glyph_name: None,
            glyph_file: None,
            glyph_text: None,
            color: None,
            size: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            tint: true,
            accent: false,
            glyph_copy: None,
            folder_tint: None,
            folder_tint_accent: false,
            glyph_revision: None,
            badge_glyph: None,
            badge_color: None,
            badge_corner: DEFAULT_CORNER.to_owned(),
            badge_size: BADGE_DEFAULT_SIZE,
        }
    }
}

fn invalid(message: impl Into<String>) -> CusticonError {
    CusticonError::InvalidSettings(message.into())
}

fn check(accepted: bool, message: impl FnOnce() -> String) -> Result<()> {
    if accepted {
        Ok(())
    } else {
        Err(invalid(message()))
    }
}

fn check_color(name: &str, color: Option<&str>) -> Result<()> {
    match color {
        Some(color) => check(is_hex_color(color), || {
            format!("invalid {name} {}", python_repr(color))
        }),
        None => Ok(()),
    }
}

fn bounds(name: &str, low: f64, high: f64) -> String {
    let [low, high] = [low, high].map(python_float_text);
    format!("{name} must be between {low} and {high}")
}

struct Reader<'a>(&'a Stored);

impl Reader<'_> {
    fn text(&self, name: &str, message: &str) -> Result<Option<String>> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(invalid(message)),
        }
    }

    fn plain_text(&self, name: &str) -> Result<Option<String>> {
        self.text(name, "invalid text in the settings")
    }

    fn flag(&self, name: &str, default: bool, message: &str) -> Result<bool> {
        match self.0.get(name) {
            None => Ok(default),
            Some(value) => value.as_bool().ok_or_else(|| invalid(message)),
        }
    }

    fn number(&self, name: &str, default: f64, message: &str) -> Result<f64> {
        match self.0.get(name) {
            None => Ok(default),
            Some(value) => value.as_f64().ok_or_else(|| invalid(message)),
        }
    }
}

impl Settings {
    pub fn named(glyph: &str) -> Self {
        Self {
            glyph_name: Some(glyph.to_owned()),
            ..Self::default()
        }
    }

    pub fn from_stored(values: &Stored) -> Result<Self> {
        let reader = Reader(values);
        let badge_text = "invalid text in the badge settings";
        let numbers = "sizes and offsets must be finite numbers";
        let tints = "invalid tint or accent setting";
        let defaults = Self::default();
        Ok(Self {
            badge_glyph: reader.text("badge_glyph", badge_text)?,
            badge_color: reader.text("badge_color", badge_text)?,
            badge_corner: match values.get("badge_corner") {
                None => defaults.badge_corner,
                Some(Value::String(corner)) => corner.clone(),
                Some(other) => return Err(invalid(format!("invalid badge corner {other}"))),
            },
            badge_size: reader.number(
                "badge_size",
                defaults.badge_size,
                "the badge size must be a finite number",
            )?,
            glyph_name: reader.plain_text("glyph_name")?,
            glyph_file: reader.plain_text("glyph_file")?,
            glyph_text: reader.plain_text("glyph_text")?,
            color: reader.plain_text("color")?,
            glyph_copy: reader.plain_text("glyph_copy")?,
            folder_tint: reader.plain_text("folder_tint")?,
            tint: reader.flag("tint", defaults.tint, tints)?,
            accent: reader.flag("accent", defaults.accent, tints)?,
            glyph_revision: match values.get("glyph_revision") {
                None | Some(Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_i64()
                        .ok_or_else(|| invalid("invalid pictogram set revision"))?,
                ),
            },
            folder_tint_accent: reader.flag(
                "folder_tint_accent",
                defaults.folder_tint_accent,
                "invalid folder tint setting",
            )?,
            size: reader.number("size", defaults.size, numbers)?,
            offset_x: reader.number("offset_x", defaults.offset_x, numbers)?,
            offset_y: reader.number("offset_y", defaults.offset_y, numbers)?,
        })
    }

    pub fn to_stored(&self) -> Stored {
        let mut values = Map::new();
        let mut set = |name: &str, value: Value| values.insert(name.to_owned(), value);
        set("glyph_name", json!(self.glyph_name));
        set("glyph_file", json!(self.glyph_file));
        set("glyph_text", json!(self.glyph_text));
        set("color", json!(self.color));
        set("size", json!(self.size));
        set("offset_x", json!(self.offset_x));
        set("offset_y", json!(self.offset_y));
        set("tint", json!(self.tint));
        set("accent", json!(self.accent));
        set("glyph_copy", json!(self.glyph_copy));
        set("folder_tint", json!(self.folder_tint));
        set("folder_tint_accent", json!(self.folder_tint_accent));
        set("glyph_revision", json!(self.glyph_revision));
        if self.badge_glyph.is_some() {
            set("badge_glyph", json!(self.badge_glyph));
            set("badge_color", json!(self.badge_color));
            set("badge_corner", json!(self.badge_corner));
            set("badge_size", json!(self.badge_size));
        }
        values
    }

    pub fn appearance(&self) -> Stored {
        let stored = self.to_stored();
        APPEARANCE_FIELDS
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), stored.get(*name)?.clone())))
            .collect()
    }

    pub fn glyph(&self) -> Glyph<'_> {
        let filled = |text: &'_ Option<String>| text.as_ref().is_some_and(|text| !text.is_empty());
        match (&self.glyph_file, &self.glyph_text, &self.glyph_name) {
            (Some(file), _, _) if filled(&self.glyph_file) => Glyph::File(file),
            (_, Some(text), _) if filled(&self.glyph_text) => Glyph::Text(text),
            (_, _, Some(name)) if filled(&self.glyph_name) => Glyph::Name(name),
            _ => Glyph::None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.validate_badge()?;
        let texts = [
            &self.glyph_name,
            &self.glyph_file,
            &self.glyph_text,
            &self.color,
            &self.glyph_copy,
            &self.folder_tint,
        ];
        let is_clean = |text: &&Option<String>| !text.iter().any(|text| text.contains('\0'));
        check(texts.iter().all(is_clean), || {
            "invalid text in the settings".to_owned()
        })?;
        check_color("folder tint", self.folder_tint.as_deref())?;
        check(!self.accent || self.color.is_none(), || {
            "choose either the system accent or a color".to_owned()
        })?;
        let numbers = [self.size, self.offset_x, self.offset_y];
        check(numbers.iter().all(|number| number.is_finite()), || {
            "sizes and offsets must be finite numbers".to_owned()
        })?;
        let sources = [&self.glyph_name, &self.glyph_file, &self.glyph_text];
        let count = sources
            .iter()
            .filter(|text| text.as_ref().is_some_and(|text| !text.is_empty()))
            .count();
        check(
            count == 1 || (count == 0 && self.badge_glyph.is_some()),
            || "choose either a symbolic icon name, a file or a text".to_owned(),
        )?;
        let length = self.glyph_text.as_ref().map_or(0, |t| t.chars().count());
        check(length <= MAX_CHARACTERS, || {
            format!("use at most {MAX_CHARACTERS} characters")
        })?;
        check(
            self.glyph_copy.iter().all(|name| is_glyph_name(name)),
            || "invalid stored pictogram".to_owned(),
        )?;
        check_color("color", self.color.as_deref())?;
        check((MIN_SIZE..=MAX_SIZE).contains(&self.size), || {
            bounds("size", MIN_SIZE, MAX_SIZE)
        })?;
        let offsets = [self.offset_x, self.offset_y];
        let is_near = |offset: &f64| (-MAX_OFFSET..=MAX_OFFSET).contains(offset);
        check(offsets.iter().all(is_near), || {
            bounds("offset", -MAX_OFFSET, MAX_OFFSET)
        })
    }

    fn validate_badge(&self) -> Result<()> {
        let is_usable = |text: &String| !text.is_empty() && !text.contains('\0');
        let texts = [&self.badge_glyph, &self.badge_color];
        check(texts.into_iter().flatten().all(is_usable), || {
            "invalid text in the badge settings".to_owned()
        })?;
        check_color("badge color", self.badge_color.as_deref())?;
        check(BADGE_CORNERS.contains(&self.badge_corner.as_str()), || {
            format!("invalid badge corner {}", python_repr(&self.badge_corner))
        })?;
        check(self.badge_size.is_finite(), || {
            "the badge size must be a finite number".to_owned()
        })?;
        check(
            (BADGE_MIN_SIZE..=BADGE_MAX_SIZE).contains(&self.badge_size),
            || bounds("the badge size", BADGE_MIN_SIZE, BADGE_MAX_SIZE),
        )
    }
}

pub fn clean_appearance(stored: &Stored) -> Option<Stored> {
    let values: Stored = APPEARANCE_FIELDS
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), stored.get(*name)?.clone())))
        .collect();
    let mut checked = values.clone();
    checked.insert("glyph_name".to_owned(), json!("x"));
    Settings::from_stored(&checked).ok()?.validate().ok()?;
    Some(values)
}

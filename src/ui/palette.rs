use std::cell::{Cell, OnceCell, RefCell};
use std::f64::consts::TAU;
use std::fmt;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{cairo, gdk};

use crate::color::{Rgb, is_hex_color, parse_hex};
use crate::i18n::gettext;
use crate::ui::colorpicker::choose_color;
use crate::ui::draft::ColorMode;
use crate::ui::hsv::hsv_to_rgb;
use crate::ui::style;
use crate::ui::widgets::{label, name_for_readers, set_class, with_classes};

pub const DEFAULT_CUSTOM: &str = "#e5a50a";

const SWATCH_SIZE: i32 = 24;
const DEFAULT_ACCENT: &str = "#3584e4";
const EDGE_OPACITY: f64 = 0.28;
const RAINBOW_WEDGES: u32 = 72;
const WEDGE_OVERLAP: f64 = 0.08;
const CENTER_GAP: f64 = 0.55;
const CENTER_DOT: f64 = 0.42;
const ACCENT_DOT: f64 = 0.36;

type Drawn = Result<(), cairo::Error>;
type OnChanged = Box<dyn Fn(ColorMode, Option<&str>)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseChoice {
    Untouched,
    Automatic,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Base,
    Accent,
    Color(&'static str),
}

struct SwatchButton {
    swatch: Swatch,
    button: gtk::ToggleButton,
    area: gtk::DrawingArea,
}

pub struct Palette {
    pub root: adw::WrapBox,
    pub custom_button: gtk::Button,
    pub value: gtk::Label,
    base: BaseChoice,
    base_label: String,
    buttons: OnceCell<Vec<SwatchButton>>,
    custom_area: gtk::DrawingArea,
    custom: RefCell<String>,
    accent: RefCell<String>,
    mode: Cell<ColorMode>,
    color: RefCell<Option<String>>,
    quiet: Cell<bool>,
    on_changed: OnChanged,
}

impl fmt::Debug for Palette {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Palette")
            .field("base", &self.base)
            .field("mode", &self.mode)
            .field("color", &self.color)
            .finish_non_exhaustive()
    }
}

pub fn palette_colors() -> [(&'static str, String); 9] {
    [
        ("#3584e4", gettext("Blue")),
        ("#2190a4", gettext("Teal")),
        ("#3a944a", gettext("Green")),
        ("#c88800", gettext("Yellow")),
        ("#ed5b00", gettext("Orange")),
        ("#e62d42", gettext("Red")),
        ("#d56199", gettext("Pink")),
        ("#9141ac", gettext("Purple")),
        ("#6f8396", gettext("Slate")),
    ]
}

fn set_color(context: &cairo::Context, color: &str) {
    let (red, green, blue): Rgb = parse_hex(color).unwrap_or_default();
    context.set_source_rgb(red, green, blue);
}

struct Disc {
    x: f64,
    y: f64,
    radius: f64,
}

impl Disc {
    fn new(width: i32, height: i32) -> Self {
        Self {
            x: f64::from(width) / 2.0,
            y: f64::from(height) / 2.0,
            radius: f64::from(width.min(height)) / 2.0 - 1.0,
        }
    }

    fn trace(&self, context: &cairo::Context, share: f64) {
        context.arc(self.x, self.y, self.radius * share, 0.0, TAU);
    }

    fn outline(context: &cairo::Context) -> Drawn {
        context.set_source_rgba(0.0, 0.0, 0.0, EDGE_OPACITY);
        context.stroke()
    }

    fn line(&self, context: &cairo::Context, points: &[(f64, f64)]) {
        for (index, (x, y)) in points.iter().enumerate() {
            let position = (self.x + self.radius * x, self.y + self.radius * y);
            if index == 0 {
                context.move_to(position.0, position.1);
            } else {
                context.line_to(position.0, position.1);
            }
        }
    }

    fn draw_swatch(
        &self,
        context: &cairo::Context,
        color: Option<&str>,
        base: Option<(BaseChoice, gdk::RGBA)>,
    ) -> Drawn {
        self.trace(context, 1.0);
        if let Some(color) = color {
            set_color(context, color);
            context.fill_preserve()?;
        }
        context.set_line_width(1.0);
        Self::outline(context)?;
        match base {
            Some((BaseChoice::Untouched, ink)) => {
                context.set_source_color(&ink);
                context.set_line_width(2.0);
                self.line(context, &[(-0.55, 0.55), (0.55, -0.55)]);
                context.stroke()
            }
            Some((BaseChoice::Automatic, ink)) => {
                context.set_source_color(&ink);
                context.set_line_width(1.8);
                self.line(context, &[(-0.45, 0.5), (0.0, -0.55), (0.45, 0.5)]);
                self.line(context, &[(-0.25, 0.15), (0.25, 0.15)]);
                context.stroke()
            }
            Some((BaseChoice::Absent, _)) | None => Ok(()),
        }
    }

    fn draw_accent(&self, context: &cairo::Context, color: &str) -> Drawn {
        self.draw_swatch(context, Some(color), None)?;
        self.trace(context, ACCENT_DOT);
        context.set_source_rgb(1.0, 1.0, 1.0);
        context.fill()
    }

    fn draw_rainbow(&self, context: &cairo::Context, chosen: Option<&str>) -> Drawn {
        let step = TAU / f64::from(RAINBOW_WEDGES);
        for index in 0..RAINBOW_WEDGES {
            let hue = f64::from(index) / f64::from(RAINBOW_WEDGES);
            let (red, green, blue) = hsv_to_rgb((hue, 0.85, 0.95));
            let start = f64::from(index) * step;
            let end = f64::from(index + 1) * step + WEDGE_OVERLAP;
            context.set_source_rgb(red, green, blue);
            context.move_to(self.x, self.y);
            context.arc(self.x, self.y, self.radius, start, end);
            context.close_path();
            context.fill()?;
        }
        self.trace(context, 1.0);
        context.set_line_width(1.0);
        Self::outline(context)?;
        let Some(chosen) = chosen else {
            return Ok(());
        };
        self.trace(context, CENTER_GAP);
        context.set_source_rgb(1.0, 1.0, 1.0);
        context.fill()?;
        self.trace(context, CENTER_DOT);
        set_color(context, chosen);
        context.fill_preserve()?;
        Self::outline(context)
    }
}

fn drawing_area() -> gtk::DrawingArea {
    gtk::DrawingArea::builder()
        .content_width(SWATCH_SIZE)
        .content_height(SWATCH_SIZE)
        .build()
}

impl Palette {
    pub fn new(title: &str, base: BaseChoice, on_changed: OnChanged) -> Rc<Self> {
        style::ensure();
        let root = adw::WrapBox::builder()
            .child_spacing(6)
            .line_spacing(8)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        name_for_readers(&root, title);
        let custom_area = drawing_area();
        let custom_button = with_classes(
            gtk::Button::builder()
                .valign(gtk::Align::Center)
                .tooltip_text(gettext("Custom"))
                .child(&custom_area)
                .build(),
            &["flat", "palette-swatch"],
        );
        name_for_readers(&custom_button, &gettext("Custom"));
        let palette = Rc::new(Self {
            root,
            custom_button,
            value: label("", &["caption", "dim-label"]),
            base,
            base_label: match base {
                BaseChoice::Automatic => gettext("Automatic"),
                BaseChoice::Untouched | BaseChoice::Absent => gettext("None"),
            },
            buttons: OnceCell::new(),
            custom_area,
            custom: RefCell::new(DEFAULT_CUSTOM.to_owned()),
            accent: RefCell::new(DEFAULT_ACCENT.to_owned()),
            mode: Cell::new(ColorMode::Base),
            color: RefCell::new(None),
            quiet: Cell::new(false),
            on_changed,
        });
        let mut choices = Vec::new();
        if base != BaseChoice::Absent {
            choices.push((Swatch::Base, palette.base_label.clone()));
            choices.push((Swatch::Accent, gettext("System Accent")));
        }
        let colors = palette_colors();
        choices.extend(colors.map(|(color, name)| (Swatch::Color(color), name)));
        let buttons = choices
            .into_iter()
            .map(|(swatch, name)| palette.add(swatch, &name))
            .collect();
        let _ = palette.buttons.set(buttons);
        palette.root.append(&palette.custom_button);
        palette.connect_custom();
        palette.refresh();
        palette
    }

    fn add(self: &Rc<Self>, swatch: Swatch, name: &str) -> SwatchButton {
        let area = drawing_area();
        let button = with_classes(
            gtk::ToggleButton::builder()
                .valign(gtk::Align::Center)
                .tooltip_text(name)
                .child(&area)
                .build(),
            &["flat", "palette-swatch"],
        );
        name_for_readers(&button, name);
        area.set_draw_func(clone!(
            #[weak(rename_to = this)]
            self,
            move |area, context, width, height| {
                let disc = Disc::new(width, height);
                let _ = match swatch {
                    Swatch::Base => {
                        disc.draw_swatch(context, None, Some((this.base, area.color())))
                    }
                    Swatch::Accent => disc.draw_accent(context, &this.accent.borrow()),
                    Swatch::Color(color) => disc.draw_swatch(context, Some(color), None),
                };
            }
        ));
        button.connect_toggled(clone!(
            #[weak(rename_to = this)]
            self,
            move |button| this.on_toggled(button, swatch)
        ));
        self.root.append(&button);
        SwatchButton {
            swatch,
            button,
            area,
        }
    }

    fn connect_custom(self: &Rc<Self>) {
        self.custom_area.set_draw_func(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, context, width, height| {
                let custom = this.custom.borrow();
                let chosen = this.custom_is_active().then_some(custom.as_str());
                let _ = Disc::new(width, height).draw_rainbow(context, chosen);
            }
        ));
        self.custom_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |button| {
                let Some(root) = button.root() else {
                    return;
                };
                let current = this.custom.borrow().clone();
                let choose = clone!(
                    #[weak]
                    this,
                    move |color: &str| this.choose_custom(color)
                );
                choose_color(&root, &current, Box::new(choose));
            }
        ));
    }

    fn buttons(&self) -> &[SwatchButton] {
        self.buttons.get().map_or(&[], Vec::as_slice)
    }

    fn button(&self, swatch: Swatch) -> Option<&SwatchButton> {
        self.buttons().iter().find(|known| known.swatch == swatch)
    }

    fn is_swatch(color: &str) -> bool {
        palette_colors().iter().any(|(known, _)| *known == color)
    }

    pub fn state(&self) -> (ColorMode, Option<String>) {
        (self.mode.get(), self.color.borrow().clone())
    }

    fn custom_is_active(&self) -> bool {
        let color = self.color.borrow();
        self.mode.get() == ColorMode::Custom
            && color.as_ref().is_some_and(|color| !Self::is_swatch(color))
    }

    fn select(&self, mode: ColorMode, color: Option<String>) {
        self.mode.set(mode);
        self.color.replace(color);
        self.refresh();
    }

    pub fn choose_custom(&self, color: &str) {
        self.custom.replace(color.to_owned());
        self.select(ColorMode::Custom, Some(color.to_owned()));
        self.emit();
    }

    pub fn choose(&self, swatch: Swatch) {
        if let Some(known) = self.button(swatch) {
            known.button.set_active(true);
        }
    }

    pub fn set_accent(&self, color: &str) {
        if !is_hex_color(color) {
            return;
        }
        let accent = color.to_lowercase();
        if let Some(known) = self.button(Swatch::Accent) {
            let tooltip = format!("{} ({accent})", gettext("System Accent"));
            known.button.set_tooltip_text(Some(&tooltip));
            known.area.queue_draw();
        }
        self.accent.replace(accent);
    }

    pub fn set_computed(&self, color: Option<&str>) {
        if let Some(known) = self.button(Swatch::Base) {
            let tooltip = match color {
                Some(color) => format!("{} ({color})", self.base_label),
                None => self.base_label.clone(),
            };
            known.button.set_tooltip_text(Some(&tooltip));
        }
    }

    pub fn set_state(&self, mode: ColorMode, color: &str) {
        if mode != ColorMode::Custom && self.base != BaseChoice::Absent {
            self.select(mode, None);
            return;
        }
        let color = if is_hex_color(color) {
            color.to_lowercase()
        } else {
            self.custom.borrow().clone()
        };
        if !Self::is_swatch(&color) {
            self.custom.replace(color.clone());
        }
        self.select(ColorMode::Custom, Some(color));
    }

    fn is_selected(&self, swatch: Swatch) -> bool {
        match swatch {
            Swatch::Base => self.mode.get() == ColorMode::Base,
            Swatch::Accent => self.mode.get() == ColorMode::Accent,
            Swatch::Color(color) => {
                self.mode.get() == ColorMode::Custom
                    && self.color.borrow().as_deref() == Some(color)
            }
        }
    }

    fn value_name(&self) -> String {
        match self.mode.get() {
            ColorMode::Base => self.base_label.clone(),
            ColorMode::Accent => gettext("System Accent"),
            ColorMode::Custom => {
                let color = self.color.borrow();
                let mut names = palette_colors().into_iter();
                let known = names.find(|(known, _)| Some(*known) == color.as_deref());
                known.map_or_else(|| gettext("Custom"), |(_, name)| name)
            }
        }
    }

    fn refresh(&self) {
        self.value.set_text(&self.value_name());
        self.quiet.set(true);
        for known in self.buttons() {
            let selected = self.is_selected(known.swatch);
            known.button.set_active(selected);
            set_class(&known.button, "selected-swatch", selected);
        }
        set_class(
            &self.custom_button,
            "selected-swatch",
            self.custom_is_active(),
        );
        self.custom_area.queue_draw();
        self.quiet.set(false);
    }

    fn emit(&self) {
        let (mode, color) = self.state();
        (self.on_changed)(mode, color.as_deref());
    }

    fn on_toggled(&self, button: &gtk::ToggleButton, swatch: Swatch) {
        if self.quiet.get() {
            return;
        }
        if !button.is_active() {
            self.refresh();
            return;
        }
        match swatch {
            Swatch::Base => self.select(ColorMode::Base, None),
            Swatch::Accent => self.select(ColorMode::Accent, None),
            Swatch::Color(color) => self.select(ColorMode::Custom, Some(color.to_owned())),
        }
        self.emit();
    }
}

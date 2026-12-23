use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};

use crate::compose::{BADGE_CORNERS, BADGE_MAX_SIZE, BADGE_MIN_SIZE};
use crate::i18n::{fill, gettext};
use crate::reports::Status;
use crate::settings::{MAX_OFFSET, MAX_SIZE, MIN_SIZE};
use crate::textglyph::MAX_CHARACTERS;
use crate::ui::cursor::{Hand, cursor_dirs};
use crate::ui::draft::{ColorMode, DEFAULT_BADGE_GLYPH, Draft};
use crate::ui::format::{folder_name, from_percent, to_percent};
use crate::ui::palette::{BaseChoice, Palette};
use crate::ui::slider::Slider;
use crate::ui::widgets::{
    breakpoint, group, horizontal, label, name_for_readers, row_of, set_class, set_margins,
    vertical, vertical_scroll, with_classes, wrapped_label,
};

pub const SMALL_SIZES: [i32; 3] = [64, 48, 32];

const COMPACT_SIZE: i32 = 96;
const BIG_SIZE: i32 = 200;
const WIDE_BIG_SIZE: i32 = 240;
const MIN_WIDTH: i32 = 330;
const PANE_WIDTH: i32 = 280;
const OFFSET_STEP: f64 = 0.005;
const SCROLL_FACTOR: f64 = 1.06;
const FRAMES_BEFORE_HIDING: u32 = 3;
const SUGGESTION_SIZE: i32 = 22;
const DEFAULT_BADGE_PERCENT: f64 = 30.0;
const CORNER_SIZE: i32 = 18;
const STACKED_CONDITION: &str = "max-width: 640sp";
const WIDE_CONDITION: &str = "min-width: 820sp";

pub const GLYPH_SIZE: i32 = 28;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Changed(Box<Draft>),
    ChooseGlyph,
    ChooseBadgeGlyph,
    BrowseGlyph,
    PickSuggestion(String),
    BannerAction,
    PreviewResized,
    ApplyStyle(String),
    DeleteStyle(String),
    SaveStyle,
}

#[derive(Debug, Default)]
pub struct Shown<'a> {
    pub status: Option<Status>,
    pub banner: Option<&'a str>,
    pub banner_action: Option<&'a str>,
}

#[derive(Debug)]
pub struct Suggestion {
    pub name: String,
    pub label: String,
    pub paintable: gdk::Paintable,
}

type FindImage = Box<dyn Fn(&str) -> Option<gdk::Paintable>>;

pub struct Pictograms {
    pub name: Box<dyn Fn(&str) -> String>,
    pub image: FindImage,
}

pub struct Editor {
    pub root: gtk::Box,
    pub choose_button: adw::SplitButton,
    pub badge_row: adw::ExpanderRow,
    pub badge_corners: adw::ToggleGroup,
    pub folder_tint_palette: Rc<Palette>,
    pub color_palette: Rc<Palette>,
    pub badge_palette: Rc<Palette>,
    pub settings: gtk::ScrolledWindow,
    pub text_row: adw::EntryRow,
    pub tint_row: adw::SwitchRow,
    pub clear_glyph_button: gtk::Button,
    pub styles_button: gtk::MenuButton,
    pub size_slider: Rc<Slider>,
    pub x_slider: Rc<Slider>,
    pub y_slider: Rc<Slider>,
    pub badge_size_slider: Rc<Slider>,
    pub hand: Hand,
    pub cursor_dirs: RefCell<Vec<PathBuf>>,
    banner: adw::Banner,
    bin: adw::BreakpointBin,
    body: gtk::Box,
    pane: gtk::ScrolledWindow,
    preview: gtk::Box,
    big: gtk::Picture,
    small_pictures: Vec<gtk::Picture>,
    sizes: gtk::Box,
    preview_note: gtk::Label,
    glyph_row: adw::ActionRow,
    glyph_image: gtk::Image,
    suggestions_box: adw::WrapBox,
    suggestions_row: adw::ActionRow,
    suggestions: RefCell<Vec<(String, gtk::Button)>>,
    badge_glyph_row: adw::ActionRow,
    badge_glyph_image: gtk::Image,
    badge_choose_button: gtk::Button,
    styles_list: gtk::ListBox,
    pub no_styles: gtk::Label,
    styles_popover: gtk::Popover,
    save_style_button: gtk::Button,
    pictograms: Pictograms,
    draft: RefCell<Option<Draft>>,
    loading: Cell<bool>,
    blocked: Cell<bool>,
    writing: Cell<bool>,
    stacked: Cell<bool>,
    status: Cell<Status>,
    preview_size: Cell<i32>,
    drag: Cell<Option<Drag>>,
    hand_frames: Cell<Option<u32>>,
    on_event: OnceCell<Box<dyn Fn(Event)>>,
}

impl fmt::Debug for Pictograms {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Pictograms").finish_non_exhaustive()
    }
}

impl fmt::Debug for Editor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Editor")
            .field("draft", &self.draft)
            .field("status", &self.status)
            .field("blocked", &self.blocked)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    offsets: (f64, f64),
    pressed: (f64, f64),
    moved: (f64, f64),
    has_moved: bool,
}

fn snapped(value: f64, lower: f64, upper: f64) -> f64 {
    let stepped = (value / OFFSET_STEP).round_ties_even() * OFFSET_STEP;
    stepped.max(lower).min(upper)
}

fn plain_row(title: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(title)
        .use_markup(false)
        .build()
}

fn palette_row(title: &str, palette: &Palette) -> adw::PreferencesRow {
    let heading = label(title, &[]);
    heading.set_hexpand(true);
    let top = horizontal(10);
    top.append(&heading);
    top.append(&palette.value);
    let content = vertical(8);
    set_margins(&content, 10, 12, 12);
    content.append(&top);
    content.append(&palette.root);
    row_of(&content)
}

fn picture(size: i32) -> gtk::Picture {
    gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(false)
        .width_request(size)
        .height_request(size)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build()
}

fn percent_range(lower: f64, upper: f64) -> (f64, f64) {
    (to_percent(lower), to_percent(upper))
}

fn corner_name(corner: &str) -> String {
    match corner {
        "tl" => gettext("Top Left"),
        "tr" => gettext("Top Right"),
        "bl" => gettext("Bottom Left"),
        _ => gettext("Bottom Right"),
    }
}

fn corner_drawing(is_left: bool, is_top: bool) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(CORNER_SIZE)
        .content_height(CORNER_SIZE)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |area, context, width, height| {
        let color = area.color();
        let (width, height) = (f64::from(width), f64::from(height));
        let [red, green, blue] = [color.red(), color.green(), color.blue()].map(f64::from);
        context.set_source_rgba(red, green, blue, 0.45);
        context.set_line_width(1.0);
        context.rectangle(1.5, 1.5, width - 3.0, height - 3.0);
        let _ = context.stroke();
        let place = |is_start, length: f64| if is_start { 4.5 } else { length - 4.5 };
        context.set_source_rgb(red, green, blue);
        context.arc(
            place(is_left, width),
            place(is_top, height),
            3.5,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = context.fill();
    });
    area
}

fn corner_toggles() -> adw::ToggleGroup {
    let group = adw::ToggleGroup::builder()
        .valign(gtk::Align::Center)
        .build();
    name_for_readers(&group, &gettext("Corner"));
    for corner in BADGE_CORNERS {
        let drawing = corner_drawing(corner.ends_with('l'), corner.starts_with('t'));
        let name = corner_name(corner);
        let toggle = adw::Toggle::builder().name(corner).tooltip(&name).build();
        toggle.set_child(Some(&drawing));
        group.add(toggle);
    }
    group
}

fn source_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some(&gettext("SVG or PNG File…")), Some("glyph.file"));
    menu.append(Some(&gettext("Letters or Symbols…")), Some("glyph.letters"));
    menu
}

impl Editor {
    pub fn new(manager_name: &str, pictograms: Pictograms) -> Rc<Self> {
        let editor = Rc::new_cyclic(|weak: &Weak<Self>| {
            let palette = |label: &str, base, choose: fn(&mut Draft, ColorMode, Option<&str>)| {
                let weak = weak.clone();
                let changed = move |mode, color: Option<&str>| {
                    if let Some(editor) = weak.upgrade() {
                        editor.update(|draft| choose(draft, mode, color));
                    }
                };
                Palette::new(label, base, Box::new(changed))
            };
            let slider = |title: &str, range, value, marked, set: fn(&mut Draft, f64)| {
                let weak = weak.clone();
                Slider::new(title, range, value, marked, move |value| {
                    if let Some(editor) = weak.upgrade() {
                        editor.update(|draft| set(draft, from_percent(value)));
                    }
                })
            };
            let offsets = percent_range(-MAX_OFFSET, MAX_OFFSET);
            let note = wrapped_label("", &["caption", "dim-label"]);
            note.set_justify(gtk::Justification::Center);
            note.set_xalign(0.5);
            note.set_max_width_chars(34);
            let styles_popover = gtk::Popover::new();
            Self {
                root: vertical(0),
                choose_button: adw::SplitButton::builder()
                    .label(gettext("Choose…"))
                    .dropdown_tooltip(gettext("Other Sources"))
                    .menu_model(&source_menu())
                    .valign(gtk::Align::Center)
                    .build(),
                badge_row: adw::ExpanderRow::builder()
                    .title(gettext("Corner Badge"))
                    .subtitle(gettext(
                        "A small colored disc with its own pictogram, next to the central one or on its own",
                    ))
                    .show_enable_switch(true)
                    .enable_expansion(false)
                    .build(),
                badge_corners: corner_toggles(),
                folder_tint_palette: palette(
                    &gettext("Folder Tint"),
                    BaseChoice::Untouched,
                    |draft, mode, color| {
                        draft.folder_tint_mode = mode;
                        if let Some(color) = color {
                            draft.folder_tint = color.to_owned();
                        }
                    },
                ),
                color_palette: palette(
                    &gettext("Pictogram Color"),
                    BaseChoice::Automatic,
                    |draft, mode, color| {
                        draft.color_mode = mode;
                        if let Some(color) = color {
                            draft.color = color.to_owned();
                        }
                    },
                ),
                badge_palette: palette(
                    &gettext("Badge Color"),
                    BaseChoice::Absent,
                    |draft, _, color| {
                        if let Some(color) = color {
                            draft.badge_color = color.to_owned();
                        }
                    },
                ),
                settings: gtk::ScrolledWindow::new(),
                text_row: adw::EntryRow::builder()
                    .title(gettext("Letters or Symbols"))
                    .tooltip_text(gettext("Type 1 to 3 characters"))
                    .build(),
                tint_row: adw::SwitchRow::builder()
                    .title(gettext("Tint the Pictogram"))
                    .subtitle(gettext("For a file: applies the chosen color"))
                    .build(),
                clear_glyph_button: with_classes(
                    gtk::Button::builder()
                        .icon_name("edit-clear-symbolic")
                        .valign(gtk::Align::Center)
                        .tooltip_text(gettext(
                            "Remove the central pictogram and keep only the corner badge",
                        ))
                        .build(),
                    &["flat"],
                ),
                styles_button: gtk::MenuButton::builder()
                    .label(gettext("Styles"))
                    .always_show_arrow(true)
                    .popover(&styles_popover)
                    .halign(gtk::Align::Center)
                    .build(),
                size_slider: slider(
                    &gettext("Size"),
                    percent_range(MIN_SIZE, MAX_SIZE),
                    100.0,
                    false,
                    |draft, size| draft.size = size,
                ),
                x_slider: slider(
                    &gettext("Horizontal"),
                    offsets,
                    0.0,
                    true,
                    |draft, offset| draft.offset_x = offset,
                ),
                y_slider: slider(&gettext("Vertical"), offsets, 0.0, true, |draft, offset| {
                    draft.offset_y = offset
                }),
                badge_size_slider: slider(
                    &gettext("Badge Size"),
                    percent_range(BADGE_MIN_SIZE, BADGE_MAX_SIZE),
                    DEFAULT_BADGE_PERCENT,
                    false,
                    |draft, size| draft.badge_size = size,
                ),
                banner: adw::Banner::new(""),
                bin: adw::BreakpointBin::new(),
                body: horizontal(0),
                pane: gtk::ScrolledWindow::new(),
                preview: vertical(16),
                big: picture(BIG_SIZE),
                small_pictures: SMALL_SIZES.map(picture).into(),
                sizes: horizontal(16),
                preview_note: note,
                glyph_row: plain_row(""),
                glyph_image: gtk::Image::builder().pixel_size(GLYPH_SIZE).build(),
                suggestions_box: adw::WrapBox::builder()
                    .child_spacing(4)
                    .line_spacing(4)
                    .align(1.0)
                    .valign(gtk::Align::Center)
                    .margin_top(6)
                    .margin_bottom(6)
                    .build(),
                suggestions_row: plain_row(&gettext("Suggestions")),
                suggestions: RefCell::default(),
                badge_glyph_row: plain_row(&gettext("Badge Pictogram")),
                badge_glyph_image: gtk::Image::builder().pixel_size(GLYPH_SIZE).build(),
                badge_choose_button: gtk::Button::builder()
                    .label(gettext("Choose…"))
                    .valign(gtk::Align::Center)
                    .build(),
                no_styles: with_classes(
                    gtk::Label::new(Some(&gettext("No saved styles yet"))),
                    &["dim-label"],
                ),
                styles_list: gtk::ListBox::builder()
                    .selection_mode(gtk::SelectionMode::None)
                    .css_classes(["navigation-sidebar"])
                    .build(),
                styles_popover,
                save_style_button: gtk::Button::with_label(&gettext("Save Current Appearance…")),
                pictograms,
                draft: RefCell::new(None),
                loading: Cell::new(false),
                blocked: Cell::new(false),
                writing: Cell::new(false),
                stacked: Cell::new(false),
                status: Cell::new(Status::Ok),
                preview_size: Cell::new(BIG_SIZE),
                drag: Cell::new(None),
                hand_frames: Cell::new(None),
                hand: Hand::default(),
                cursor_dirs: RefCell::new(cursor_dirs()),
                on_event: OnceCell::new(),
            }
            .with_layout(manager_name)
        });
        editor.connect();
        editor
    }

    pub fn connect_event(&self, handler: impl Fn(Event) + 'static) {
        let _ = self.on_event.set(Box::new(handler));
    }

    fn send(&self, event: Event) {
        if let Some(handler) = self.on_event.get() {
            handler(event);
        }
    }

    fn with_layout(mut self, manager_name: &str) -> Self {
        self.fill_preview();
        self.fill_styles();
        self.settings = vertical_scroll(&self.settings_column(manager_name));
        self.settings.set_hexpand(true);
        self.settings.add_css_class("undershoot-top");
        self.pane.set_hscrollbar_policy(gtk::PolicyType::Never);
        self.pane.set_propagate_natural_height(true);
        self.pane.set_width_request(PANE_WIDTH);
        self.pane.set_child(Some(&self.preview));
        self.body.append(&self.pane);
        self.body.append(&self.settings);
        self.bin.set_size_request(MIN_WIDTH, 200);
        self.bin.set_vexpand(true);
        let layers = gtk::Overlay::builder().child(&self.body).build();
        layers.add_overlay(&self.hand);
        self.bin.set_child(Some(&layers));
        self.root.set_hexpand(true);
        self.root.append(&self.banner);
        self.root.append(&self.bin);
        self
    }

    fn fill_preview(&self) {
        self.end_drag();
        self.big.set_tooltip_text(Some(&gettext(
            "Drag the pictogram to move it, scroll to resize it",
        )));
        self.sizes.set_halign(gtk::Align::Center);
        for (size, picture) in SMALL_SIZES.iter().zip(&self.small_pictures) {
            let text = fill(&gettext("%d px"), &[("%d", &size.to_string())]);
            let caption = gtk::Label::new(Some(&text));
            caption.add_css_class("caption");
            caption.add_css_class("dim-label");
            let figure = vertical(2);
            figure.set_valign(gtk::Align::End);
            figure.append(picture);
            figure.append(&caption);
            self.sizes.append(&figure);
        }
        let details = vertical(14);
        details.set_valign(gtk::Align::Center);
        details.append(&self.sizes);
        details.append(&self.styles_button);
        details.append(&self.preview_note);
        set_margins(&self.preview, 12, 16, 16);
        self.preview.set_valign(gtk::Align::Start);
        self.preview.set_halign(gtk::Align::Center);
        self.preview.append(&self.big);
        self.preview.append(&details);
    }

    fn settings_column(&self, manager_name: &str) -> adw::Clamp {
        self.glyph_row.add_prefix(&self.glyph_image);
        self.glyph_row.set_title_lines(2);
        name_for_readers(
            &self.clear_glyph_button,
            &gettext("Remove the central pictogram"),
        );
        self.glyph_row.add_suffix(&self.clear_glyph_button);
        self.glyph_row.add_suffix(&self.choose_button);
        self.suggestions_row.add_suffix(&self.suggestions_box);
        self.suggestions_row.set_visible(false);
        self.text_row.set_visible(false);
        self.tint_row.set_visible(false);
        let hint = fill(
            &gettext("After applying, press F5 in %s if the icon does not show up."),
            &[("%s", manager_name)],
        );
        let column = vertical(24);
        set_margins(&column, 12, 24, 12);
        column.append(&group(
            &gettext("Pictogram"),
            &[
                self.glyph_row.upcast_ref(),
                self.text_row.upcast_ref(),
                self.tint_row.upcast_ref(),
                self.suggestions_row.upcast_ref(),
            ],
        ));
        column.append(&group(
            &gettext("Colors"),
            &[
                palette_row(&gettext("Folder Tint"), &self.folder_tint_palette).upcast_ref(),
                palette_row(&gettext("Pictogram Color"), &self.color_palette).upcast_ref(),
            ],
        ));
        column.append(&group(
            &gettext("Size and Position"),
            &[
                row_of(&self.size_slider.row).upcast_ref(),
                row_of(&self.x_slider.row).upcast_ref(),
                row_of(&self.y_slider.row).upcast_ref(),
            ],
        ));
        self.fill_badge();
        column.append(&group("", &[self.badge_row.upcast_ref()]));
        column.append(&wrapped_label(&hint, &["caption", "dim-label"]));
        adw::Clamp::builder()
            .maximum_size(600)
            .tightening_threshold(480)
            .child(&column)
            .build()
    }

    fn fill_badge(&self) {
        self.badge_glyph_row.add_prefix(&self.badge_glyph_image);
        self.badge_glyph_row.add_suffix(&self.badge_choose_button);
        let corner = plain_row(&gettext("Corner"));
        corner.add_suffix(&self.badge_corners);
        self.badge_row.add_row(&self.badge_glyph_row);
        self.badge_row.add_row(&corner);
        self.badge_row
            .add_row(&palette_row(&gettext("Badge Color"), &self.badge_palette));
        self.badge_row.add_row(&row_of(&self.badge_size_slider.row));
    }

    fn fill_styles(&self) {
        set_margins(&self.no_styles, 12, 12, 0);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(240)
            .min_content_width(260)
            .child(&self.styles_list)
            .build();
        let content = vertical(6);
        set_margins(&content, 6, 6, 6);
        self.no_styles
            .bind_property("visible", &scrolled, "visible")
            .sync_create()
            .invert_boolean()
            .build();
        content.append(&self.no_styles);
        content.append(&scrolled);
        content.append(&self.save_style_button);
        self.styles_popover.set_child(Some(&content));
    }

    fn connect(self: &Rc<Self>) {
        self.choose_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.send(Event::ChooseGlyph)
        ));
        self.badge_choose_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.send(Event::ChooseBadgeGlyph)
        ));
        self.save_style_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.styles_popover.popdown();
                this.send(Event::SaveStyle);
            }
        ));
        self.banner.connect_button_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.send(Event::BannerAction)
        ));
        self.clear_glyph_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                if let Some(draft) = this.draft() {
                    this.show(draft.without_glyph());
                }
            }
        ));
        self.tint_row.connect_active_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                let tint = row.is_active();
                this.update(|draft| draft.tint = tint);
            }
        ));
        self.text_row.connect_changed(clone!(
            #[weak(rename_to = this)]
            self,
            move |entry| this.on_text_changed(entry)
        ));
        self.badge_row.connect_enable_expansion_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |row| this.on_badge_switch(row.enables_expansion())
        ));
        self.badge_corners.connect_active_name_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |group| {
                if let Some(corner) = group.active_name() {
                    this.update(|draft| draft.badge_corner = corner.into());
                }
            }
        ));
        self.connect_sources();
        self.connect_gestures();
        self.connect_layouts();
    }

    fn connect_sources(self: &Rc<Self>) {
        let file = gio::SimpleAction::new("file", None);
        file.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _| this.send(Event::BrowseGlyph)
        ));
        let letters = gio::SimpleAction::new("letters", None);
        letters.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _| this.write_letters()
        ));
        let actions = gio::SimpleActionGroup::new();
        actions.add_action(&file);
        actions.add_action(&letters);
        self.root.insert_action_group("glyph", Some(&actions));
    }

    pub fn write_letters(&self) {
        self.writing.set(true);
        self.text_row.set_visible(true);
        self.text_row.grab_focus();
    }

    fn show_pointer(&self, name: &str) {
        self.big.set_cursor_from_name(Some(name));
        if let Some(window) = self.big.root() {
            window.set_cursor_from_name(Some("default"));
            window.set_cursor(None);
        }
    }

    fn end_drag(&self) {
        self.drag.set(None);
        self.hand_frames.set(None);
        self.hand.place(None);
        self.show_pointer("grab");
    }

    fn finish_drag(&self) {
        let drag = self.drag.get();
        self.end_drag();
        if drag.is_some_and(|drag| drag.has_moved) {
            let settled = |offset| snapped(offset, -MAX_OFFSET, MAX_OFFSET);
            self.update_directly(|draft| {
                draft.offset_x = settled(draft.offset_x);
                draft.offset_y = settled(draft.offset_y);
            });
        }
    }

    fn whole_pixels(&self, distance: f64) -> f64 {
        let scale = self.hand.pixel_scale();
        (distance * scale).round() / scale
    }

    fn begin_drag(self: &Rc<Self>, x: f64, y: f64) {
        self.show_pointer("grabbing");
        let Some(draft) = self.draft().filter(Draft::has_glyph) else {
            return;
        };
        self.drag.set(Some(Drag {
            offsets: (draft.offset_x, draft.offset_y),
            pressed: (self.whole_pixels(x), self.whole_pixels(y)),
            moved: (0.0, 0.0),
            has_moved: false,
        }));
        self.hand.prepare(&self.cursor_dirs.borrow());
        self.follow_pointer();
    }

    fn move_drag(&self, dx: f64, dy: f64) {
        let Some(mut drag) = self.drag.get() else {
            return;
        };
        drag.moved = (self.whole_pixels(dx), self.whole_pixels(dy));
        drag.has_moved |= drag.moved != (0.0, 0.0);
        self.drag.set(Some(drag));
        if !drag.has_moved {
            return;
        }
        let side = f64::from(self.preview_size.get());
        let moved = |start: f64, by: f64| (start + by / side).clamp(-MAX_OFFSET, MAX_OFFSET);
        self.update_directly(|draft| {
            draft.offset_x = moved(drag.offsets.0, drag.moved.0);
            draft.offset_y = moved(drag.offsets.1, drag.moved.1);
        });
    }

    fn follow_pointer(self: &Rc<Self>) {
        let Some(drag) = self.drag.get() else {
            return;
        };
        let place = gtk::graphene::Point::new(
            (drag.pressed.0 + drag.moved.0) as f32,
            (drag.pressed.1 + drag.moved.1) as f32,
        );
        let place = self.big.compute_point(&self.hand, &place);
        let place = place.map(|place| (f64::from(place.x()), f64::from(place.y())));
        if !self.hand.place(place) {
            if self.hand_frames.take().is_some() {
                self.show_pointer("grabbing");
            }
            return;
        }
        if self.hand_frames.get().is_some() {
            return;
        }
        self.hand_frames.set(Some(0));
        self.hand.add_tick_callback(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move |_, _| {
                let Some(frames) = this.hand_frames.get() else {
                    return glib::ControlFlow::Break;
                };
                this.hand_frames.set(Some(frames + 1));
                if frames + 1 < FRAMES_BEFORE_HIDING {
                    return glib::ControlFlow::Continue;
                }
                this.big.set_cursor_from_name(Some("none"));
                glib::ControlFlow::Break
            }
        ));
    }

    fn connect_gestures(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, x, y| this.begin_drag(x, y)
        ));
        drag.connect_drag_update(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, dx, dy| this.move_drag(dx, dy)
        ));
        drag.connect_drag_end(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _| this.finish_drag()
        ));
        drag.connect_cancel(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _| this.finish_drag()
        ));
        self.big.add_controller(drag);
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, dy| {
                let Some(draft) = this.draft().filter(|draft| draft.has_glyph() && dy != 0.0)
                else {
                    return glib::Propagation::Proceed;
                };
                let size = snapped(draft.size * SCROLL_FACTOR.powf(-dy), MIN_SIZE, MAX_SIZE);
                this.update_directly(|draft| draft.size = size);
                glib::Propagation::Stop
            }
        ));
        self.big.add_controller(wheel);
    }

    fn connect_layouts(self: &Rc<Self>) {
        if let Some(stacked) = breakpoint(STACKED_CONDITION) {
            stacked.connect_apply(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.arrange(true, COMPACT_SIZE)
            ));
            stacked.connect_unapply(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.arrange(false, BIG_SIZE)
            ));
            self.bin.add_breakpoint(stacked);
        }
        if let Some(wide) = breakpoint(WIDE_CONDITION) {
            wide.connect_apply(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.set_preview_size(WIDE_BIG_SIZE)
            ));
            wide.connect_unapply(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.set_preview_size(BIG_SIZE)
            ));
            self.bin.add_breakpoint(wide);
        }
    }

    fn arrange(&self, stacked: bool, size: i32) {
        self.stacked.set(stacked);
        let (body, preview) = if stacked {
            (gtk::Orientation::Vertical, gtk::Orientation::Horizontal)
        } else {
            (gtk::Orientation::Horizontal, gtk::Orientation::Vertical)
        };
        self.body.set_orientation(body);
        self.preview.set_orientation(preview);
        self.refresh_note();
        self.set_preview_size(size);
    }

    fn refresh_note(&self) {
        self.preview_note
            .set_visible(self.blocked.get() || !self.stacked.get());
        self.sizes.set_visible(!self.blocked.get());
    }

    fn set_preview_size(&self, size: i32) {
        if self.preview_size.replace(size) != size {
            self.big.set_size_request(size, size);
            self.send(Event::PreviewResized);
        }
    }

    pub fn preview_size(&self) -> i32 {
        self.preview_size.get()
    }

    pub fn draft(&self) -> Option<Draft> {
        self.draft.borrow().clone()
    }

    pub fn set_styles(self: &Rc<Self>, names: &[String]) {
        self.no_styles.set_visible(names.is_empty());
        self.styles_list.remove_all();
        for name in names {
            let choose = with_classes(
                gtk::Button::builder().label(name).hexpand(true).build(),
                &["flat"],
            );
            if let Some(text) = choose.child() {
                text.set_halign(gtk::Align::Start);
            }
            let title = gettext("Delete Style");
            let delete = with_classes(
                gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text(&title)
                    .build(),
                &["flat"],
            );
            name_for_readers(&delete, &title);
            choose.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                name,
                move |_| {
                    this.styles_popover.popdown();
                    this.send(Event::ApplyStyle(name.clone()));
                }
            ));
            delete.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                name,
                move |_| this.send(Event::DeleteStyle(name.clone()))
            ));
            let row = horizontal(6);
            row.append(&choose);
            row.append(&delete);
            self.styles_list.append(&row);
        }
    }

    pub fn load(&self, draft: Draft, shown: &Shown<'_>) {
        self.end_drag();
        self.loading.set(true);
        self.writing.set(false);
        self.status.set(shown.status.unwrap_or(Status::Ok));
        self.draft.replace(Some(draft.clone()));
        self.show_draft(&draft);
        self.banner.set_title(shown.banner.unwrap_or_default());
        self.banner.set_button_label(shown.banner_action);
        self.banner.set_revealed(shown.banner.is_some());
        self.loading.set(false);
    }

    fn glyph_text(&self, draft: &Draft) -> String {
        let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        if let Some(name) = filled(&draft.glyph_name) {
            return (self.pictograms.name)(&name);
        }
        if let Some(file) = filled(&draft.glyph_file) {
            return folder_name(Path::new(&file));
        }
        match filled(&draft.glyph_text) {
            Some(text) => fill(&gettext("“%s”"), &[("%s", &text)]),
            None => gettext("No pictogram chosen"),
        }
    }

    fn show_glyph(&self, draft: &Draft) {
        self.glyph_row.set_title(&self.glyph_text(draft));
        let named = draft.glyph_name.as_deref();
        match named.and_then(|name| (self.pictograms.image)(name)) {
            Some(image) => self.glyph_image.set_paintable(Some(&image)),
            None => self
                .glyph_image
                .set_icon_name(Some(if draft.glyph_file.is_some() {
                    "document-open-symbolic"
                } else {
                    "insert-text-symbolic"
                })),
        }
        self.glyph_image
            .set_visible(draft.has_glyph() || self.writing.get());
        self.text_row
            .set_visible(self.writing.get() || draft.glyph_text.is_some());
        self.tint_row.set_visible(draft.glyph_file.is_some());
        self.clear_glyph_button
            .set_visible(draft.has_glyph() && draft.badge_on);
        for (name, button) in self.suggestions.borrow().iter() {
            set_class(button, "flat", named != Some(name));
        }
    }

    fn show_draft(&self, draft: &Draft) {
        let text = draft.glyph_text.as_deref().unwrap_or_default();
        if self.text_row.text() != text {
            self.text_row.set_text(text);
        }
        self.show_glyph(draft);
        self.tint_row.set_active(draft.tint);
        self.folder_tint_palette
            .set_state(draft.folder_tint_mode, &draft.folder_tint);
        self.color_palette.set_state(draft.color_mode, &draft.color);
        self.show_badge(draft);
        self.show_sliders(draft);
    }

    fn show_badge(&self, draft: &Draft) {
        self.badge_row.set_enable_expansion(draft.badge_on);
        self.badge_row.set_expanded(draft.badge_on);
        let name = draft.badge_glyph.as_deref();
        self.badge_glyph_row.set_subtitle(&match name {
            Some(name) => (self.pictograms.name)(name),
            None => gettext("No pictogram chosen"),
        });
        let image = name.and_then(|name| (self.pictograms.image)(name));
        self.badge_glyph_image.set_paintable(image.as_ref());
        self.badge_palette
            .set_state(ColorMode::Custom, &draft.badge_color);
        self.badge_corners
            .set_active_name(Some(&draft.badge_corner));
        self.badge_size_slider
            .set_value(to_percent(draft.badge_size));
    }

    fn show_sliders(&self, draft: &Draft) {
        self.size_slider.set_value(to_percent(draft.size));
        self.x_slider.set_value(to_percent(draft.offset_x));
        self.y_slider.set_value(to_percent(draft.offset_y));
    }

    pub fn show(&self, draft: Draft) {
        self.loading.set(true);
        self.writing.set(false);
        self.draft.replace(Some(draft.clone()));
        self.show_draft(&draft);
        self.loading.set(false);
        self.emit_change();
    }

    pub fn set_accent_color(&self, color: &str) {
        self.folder_tint_palette.set_accent(color);
        self.color_palette.set_accent(color);
    }

    pub fn set_computed(&self, color: Option<&str>, folder_tint: Option<&str>) {
        self.color_palette.set_computed(color);
        self.folder_tint_palette.set_computed(folder_tint);
    }

    pub fn set_suggestions(self: &Rc<Self>, suggestions: &[Suggestion]) {
        while let Some(child) = self.suggestions_box.first_child() {
            self.suggestions_box.remove(&child);
        }
        let chosen = self.draft().and_then(|draft| draft.glyph_name);
        let mut buttons = Vec::new();
        for suggestion in suggestions {
            let image = gtk::Image::from_paintable(Some(&suggestion.paintable));
            image.set_pixel_size(SUGGESTION_SIZE);
            let button = gtk::Button::builder()
                .tooltip_text(&suggestion.label)
                .child(&image)
                .build();
            set_class(&button, "flat", chosen.as_ref() != Some(&suggestion.name));
            name_for_readers(&button, &suggestion.label);
            let name = suggestion.name.clone();
            button.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                name,
                move |_| this.send(Event::PickSuggestion(name.clone()))
            ));
            self.suggestions_box.append(&button);
            buttons.push((name, button));
        }
        self.suggestions.replace(buttons);
        self.suggestions_row.set_visible(!suggestions.is_empty());
    }

    pub fn set_preview(
        self: &Rc<Self>,
        big: Option<&gdk::Texture>,
        small: &[gdk::Texture],
        note: &str,
    ) {
        self.big.set_paintable(big);
        self.follow_pointer();
        for (index, picture) in self.small_pictures.iter().enumerate() {
            picture.set_paintable(small.get(index));
        }
        self.preview_note.set_text(note);
        self.blocked.set(big.is_none());
        self.refresh_note();
    }

    pub fn can_apply(&self) -> bool {
        let draft = self.draft.borrow();
        let is_ready = draft.as_ref().is_some_and(Draft::is_ready);
        is_ready && self.status.get() != Status::FolderMissing && !self.blocked.get()
    }

    pub fn can_reset(&self) -> bool {
        let draft = self.draft.borrow();
        draft
            .as_ref()
            .is_some_and(|draft| !draft.has_default_appearance())
    }

    fn emit_change(&self) {
        if let Some(draft) = self.draft() {
            self.send(Event::Changed(Box::new(draft)));
        }
    }

    fn update(&self, change: impl FnOnce(&mut Draft)) {
        if self.loading.get() {
            return;
        }
        match self.draft.borrow_mut().as_mut() {
            Some(draft) => change(draft),
            None => return,
        }
        self.emit_change();
    }

    fn update_directly(&self, change: impl FnOnce(&mut Draft)) {
        self.update(change);
        if let Some(draft) = self.draft() {
            self.loading.set(true);
            self.show_sliders(&draft);
            self.loading.set(false);
        }
    }

    fn on_text_changed(&self, entry: &adw::EntryRow) {
        let Some(draft) = self.draft().filter(|_| !self.loading.get()) else {
            return;
        };
        let text = entry.text();
        if text.chars().count() > MAX_CHARACTERS {
            let shortened: String = text.chars().take(MAX_CHARACTERS).collect();
            entry.set_text(&shortened);
            return;
        }
        let draft = draft.with_glyph_text(&text);
        self.writing.set(true);
        self.show_glyph(&draft);
        self.draft.replace(Some(draft));
        self.emit_change();
    }

    fn on_badge_switch(&self, active: bool) {
        let Some(mut draft) = self.draft().filter(|_| !self.loading.get()) else {
            return;
        };
        draft.badge_on = active;
        if active && draft.badge_glyph.is_none() {
            draft.badge_glyph = Some(DEFAULT_BADGE_GLYPH.to_owned());
        }
        self.draft.replace(Some(draft.clone()));
        self.loading.set(true);
        self.show_badge(&draft);
        self.show_glyph(&draft);
        self.loading.set(false);
        self.emit_change();
    }
}

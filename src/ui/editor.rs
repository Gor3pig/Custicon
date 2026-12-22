use std::cell::{Cell, OnceCell, RefCell};
use std::fmt;
use std::path::Path;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, pango};

use crate::compose::{BADGE_CORNERS, BADGE_MAX_SIZE, BADGE_MIN_SIZE};
use crate::i18n::{count_text, fill, gettext};
use crate::iconsets::{IconSets, Language};
use crate::reports::Status;
use crate::settings::{MAX_OFFSET, MAX_SIZE, MIN_SIZE};
use crate::textglyph::MAX_CHARACTERS;
use crate::ui::draft::{ColorMode, DEFAULT_BADGE_GLYPH, Draft};
use crate::ui::format::{display_path, folder_name, from_percent, to_percent};
use crate::ui::palette::{BaseChoice, Palette};
use crate::ui::slider::{LABEL_WIDTH, Slider};
use crate::ui::widgets::{
    breakpoint, horizontal, label, name_for_readers, set_class, set_margins, short_label, vertical,
    vertical_scroll, with_classes, wrapped_label,
};

pub const SMALL_SIZES: [i32; 3] = [64, 48, 32];

const BIG_SIZE: i32 = 180;
const WIDE_BIG_SIZE: i32 = 240;
const MIN_WIDTH: i32 = 330;
const OFFSET_STEP: f64 = 0.005;
const SCROLL_FACTOR: f64 = 1.06;
const SUGGESTION_SIZE: i32 = 22;
const DEFAULT_BADGE_PERCENT: f64 = 30.0;
const NARROW_CONDITION: &str = "max-width: 600sp";
const WIDE_CONDITION: &str = "min-width: 820sp";

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Changed(Box<Draft>),
    Apply,
    Remove,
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
    pub existing: bool,
    pub status: Option<Status>,
    pub banner: Option<&'a str>,
    pub banner_action: Option<&'a str>,
    pub remove_label: Option<&'a str>,
}

#[derive(Debug)]
pub struct Suggestion {
    pub name: String,
    pub label: String,
    pub paintable: gdk::Paintable,
}

pub struct Editor {
    pub root: gtk::Box,
    pub choose_button: gtk::Button,
    pub badge_switch: gtk::Switch,
    pub badge_corners: Vec<(&'static str, gtk::ToggleButton)>,
    pub folder_tint_palette: Rc<Palette>,
    pub color_palette: Rc<Palette>,
    pub badge_palette: Rc<Palette>,
    pub scrolled: gtk::ScrolledWindow,
    pub apply_button: gtk::Button,
    pub remove_button: gtk::Button,
    pub reset_button: gtk::Button,
    pub text_row: gtk::Entry,
    pub size_slider: Rc<Slider>,
    pub x_slider: Rc<Slider>,
    pub y_slider: Rc<Slider>,
    pub badge_size_slider: Rc<Slider>,
    banner: adw::Banner,
    big: gtk::Picture,
    small_pictures: Vec<gtk::Picture>,
    name_label: gtk::Label,
    path_label: gtk::Label,
    preview_note: gtk::Label,
    glyph_label: gtk::Label,
    clear_glyph_button: gtk::Button,
    suggestions_box: adw::WrapBox,
    suggestions_row: gtk::Box,
    browse_button: gtk::Button,
    tint_row: gtk::CheckButton,
    badge_glyph_label: gtk::Label,
    badge_choose_button: gtk::Button,
    badge_divider: gtk::Separator,
    badge_details: gtk::Box,
    styles_list: gtk::ListBox,
    styles_popover: gtk::Popover,
    save_style_button: gtk::Button,
    icon_sets: Box<dyn Fn() -> Rc<IconSets>>,
    draft: RefCell<Option<Draft>>,
    loading: Cell<bool>,
    blocked: Cell<bool>,
    status: Cell<Status>,
    preview_size: Cell<i32>,
    drag_origin: Cell<Option<(f64, f64)>>,
    on_event: OnceCell<Box<dyn Fn(Event)>>,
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

fn snapped(value: f64, lower: f64, upper: f64) -> f64 {
    let stepped = (value / OFFSET_STEP).round_ties_even() * OFFSET_STEP;
    stepped.max(lower).min(upper)
}

fn labelled_row(title: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let heading = wrapped_label(title, &["heading"]);
    heading.set_width_chars(LABEL_WIDTH);
    heading.set_valign(gtk::Align::Center);
    widget.set_hexpand(true);
    let row = horizontal(10);
    set_margins(&row, 8, 8, 12);
    row.append(&heading);
    row.append(widget);
    row
}

fn stacked(rows: &[&gtk::Box]) -> gtk::Box {
    let stack = vertical(0);
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            stack.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        stack.append(*row);
    }
    stack
}

fn card_of(rows: &[&gtk::Box]) -> gtk::Box {
    let card = stacked(rows);
    card.add_css_class("card");
    card
}

fn picture(size: i32) -> gtk::Picture {
    gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(false)
        .width_request(size)
        .height_request(size)
        .build()
}

fn centered_button(text: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(text)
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

fn corner_buttons() -> (gtk::Grid, Vec<(&'static str, gtk::ToggleButton)>) {
    let grid = gtk::Grid::builder()
        .row_spacing(6)
        .column_spacing(6)
        .halign(gtk::Align::End)
        .build();
    let mut buttons: Vec<(&'static str, gtk::ToggleButton)> = Vec::new();
    let places = [(0, 0), (1, 0), (0, 1), (1, 1)];
    for (corner, (column, row)) in BADGE_CORNERS.into_iter().zip(places) {
        let side = |is_start| {
            if is_start {
                gtk::Align::Start
            } else {
                gtk::Align::End
            }
        };
        let mark = horizontal(0);
        mark.set_halign(side(column == 0));
        mark.set_valign(side(row == 0));
        mark.append(
            &gtk::Image::builder()
                .icon_name("media-record-symbolic")
                .pixel_size(12)
                .build(),
        );
        let name = corner_name(corner);
        let button = gtk::ToggleButton::builder()
            .tooltip_text(&name)
            .width_request(34)
            .height_request(34)
            .child(&mark)
            .build();
        name_for_readers(&button, &name);
        button.set_group(buttons.first().map(|(_, first)| first));
        grid.attach(&button, column, row, 1, 1);
        buttons.push((corner, button));
    }
    (grid, buttons)
}

fn folder_tooltip(folder: &Path) -> String {
    if folder.is_symlink()
        && let Ok(target) = folder.canonicalize()
    {
        return fill(
            &gettext("Link to %s"),
            &[("%s", &target.display().to_string())],
        );
    }
    folder.display().to_string()
}

impl Editor {
    pub fn new(manager_name: &str, icon_sets: Box<dyn Fn() -> Rc<IconSets>>) -> Rc<Self> {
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
            let suggestions_box = adw::WrapBox::builder()
                .child_spacing(6)
                .line_spacing(6)
                .hexpand(true)
                .build();
            let details = &["caption", "dim-label"];
            let name_label = short_label(&["title-3"], pango::EllipsizeMode::End);
            name_label.set_wrap(true);
            let styles_list = gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["navigation-sidebar"])
                .build();
            Self {
                root: vertical(0),
                choose_button: centered_button(&gettext("Choose…")),
                badge_switch: gtk::Switch::builder().valign(gtk::Align::Center).build(),
                badge_corners: Vec::new(),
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
                scrolled: gtk::ScrolledWindow::new(),
                apply_button: gtk::Button::with_label(&gettext("Apply")),
                remove_button: gtk::Button::with_label(&gettext("Remove Icon")),
                reset_button: gtk::Button::with_label(&gettext("Reset to Defaults")),
                text_row: gtk::Entry::builder()
                    .width_chars(12)
                    .placeholder_text(gettext("Letters or Symbols"))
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
                big: picture(BIG_SIZE),
                small_pictures: SMALL_SIZES.map(picture).into(),
                name_label,
                path_label: short_label(&["dim-label", "caption"], pango::EllipsizeMode::Middle),
                preview_note: wrapped_label("", details),
                glyph_label: short_label(&["heading"], pango::EllipsizeMode::End),
                clear_glyph_button: gtk::Button::builder()
                    .icon_name("edit-clear-symbolic")
                    .valign(gtk::Align::Center)
                    .tooltip_text(gettext(
                        "Remove the central pictogram and keep only the corner badge",
                    ))
                    .build(),
                suggestions_row: labelled_row(&gettext("Suggestions"), &suggestions_box),
                suggestions_box,
                browse_button: gtk::Button::with_label(&gettext("SVG or PNG File…")),
                tint_row: gtk::CheckButton::builder()
                    .label(gettext("Tint the Pictogram"))
                    .tooltip_text(gettext("For a file: applies the chosen color"))
                    .build(),
                badge_glyph_label: short_label(&["dim-label"], pango::EllipsizeMode::End),
                badge_choose_button: centered_button(&gettext("Choose…")),
                badge_divider: gtk::Separator::new(gtk::Orientation::Horizontal),
                badge_details: vertical(0),
                styles_list,
                styles_popover: gtk::Popover::new(),
                save_style_button: gtk::Button::with_label(&gettext("Save Current Appearance…")),
                icon_sets,
                draft: RefCell::new(None),
                loading: Cell::new(false),
                blocked: Cell::new(false),
                status: Cell::new(Status::Ok),
                preview_size: Cell::new(BIG_SIZE),
                drag_origin: Cell::new(None),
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
        let columns = horizontal(16);
        set_margins(&columns, 14, 12, 16);
        columns.set_valign(gtk::Align::Start);
        columns.append(&self.preview_column());
        columns.append(&self.controls_column());
        let badge = self.badge_card();
        set_margins(&badge, 0, 12, 16);
        let content = vertical(0);
        content.append(&columns);
        content.append(&badge);
        let clamp = adw::Clamp::builder()
            .maximum_size(960)
            .tightening_threshold(720)
            .child(&content)
            .build();
        self.scrolled = vertical_scroll(&clamp);
        let buttons = self.action_buttons();
        let body = vertical(0);
        body.append(&self.scrolled);
        body.append(&action_bar(manager_name, &buttons));
        let bin = adw::BreakpointBin::builder()
            .width_request(MIN_WIDTH)
            .height_request(200)
            .vexpand(true)
            .child(&body)
            .build();
        if let Some(narrow) = breakpoint(NARROW_CONDITION) {
            let stacked = gtk::Orientation::Vertical.to_value();
            narrow.add_setter(&columns, "orientation", Some(&stacked));
            narrow.add_setter(&buttons, "orientation", Some(&stacked));
            bin.add_breakpoint(narrow);
        }
        self.root.set_hexpand(true);
        self.root.append(&self.banner);
        self.root.append(&bin);
        self
    }

    fn preview_column(&self) -> gtk::Box {
        self.big.set_cursor_from_name(Some("grab"));
        self.big.set_tooltip_text(Some(&gettext(
            "Drag the pictogram to move it, scroll to resize it",
        )));
        let stage = horizontal(0);
        stage.set_halign(gtk::Align::Center);
        set_margins(&stage, 14, 4, 14);
        stage.append(&self.big);
        let info = vertical(2);
        set_margins(&info, 0, 0, 14);
        info.append(&self.name_label);
        info.append(&self.path_label);
        let sizes = horizontal(16);
        set_margins(&sizes, 10, 12, 14);
        sizes.set_valign(gtk::Align::End);
        for (size, picture) in SMALL_SIZES.iter().zip(&self.small_pictures) {
            let text = fill(&gettext("%d px"), &[("%d", &size.to_string())]);
            let caption = gtk::Label::new(Some(&text));
            caption.add_css_class("caption");
            caption.add_css_class("dim-label");
            let figure = vertical(2);
            figure.set_valign(gtk::Align::End);
            figure.append(picture);
            figure.append(&caption);
            sizes.append(&figure);
        }
        let card = vertical(0);
        card.add_css_class("card");
        card.append(&stage);
        card.append(&info);
        card.append(&sizes);
        let column = vertical(8);
        column.set_valign(gtk::Align::Start);
        column.append(&card);
        column.append(&self.preview_note);
        column
    }

    fn controls_column(&self) -> gtk::Box {
        self.glyph_label.set_hexpand(true);
        name_for_readers(
            &self.clear_glyph_button,
            &gettext("Remove the central pictogram"),
        );
        let chip = horizontal(8);
        chip.append(&self.glyph_label);
        chip.append(&self.choose_button);
        chip.append(&self.clear_glyph_button);
        self.suggestions_row.set_visible(false);
        let sources = adw::WrapBox::builder()
            .child_spacing(8)
            .line_spacing(8)
            .build();
        sources.append(&self.browse_button);
        sources.append(
            &gtk::MenuButton::builder()
                .label(gettext("Letters or Symbols…"))
                .popover(&self.letters_popover())
                .build(),
        );
        sources.append(&self.tint_row);
        let column = vertical(10);
        column.set_hexpand(true);
        column.set_valign(gtk::Align::Start);
        column.append(&card_of(&[
            &labelled_row(&gettext("Pictogram"), &chip),
            &self.suggestions_row,
            &labelled_row(&gettext("Folder Tint"), &self.folder_tint_palette.root),
            &labelled_row(&gettext("Pictogram Color"), &self.color_palette.root),
        ]));
        column.append(&card_of(&[
            &self.size_slider.row,
            &self.x_slider.row,
            &self.y_slider.row,
        ]));
        column.append(&sources);
        column
    }

    fn letters_popover(&self) -> gtk::Popover {
        let content = vertical(6);
        set_margins(&content, 10, 10, 10);
        content.append(&label(
            &gettext("Type 1 to 3 characters"),
            &["caption", "dim-label"],
        ));
        content.append(&self.text_row);
        gtk::Popover::builder().child(&content).build()
    }

    fn badge_card(&mut self) -> gtk::Box {
        let subtitle = wrapped_label(
            &gettext(
                "A small colored disc with its own pictogram, next to the central one or on its own",
            ),
            &["caption", "dim-label"],
        );
        subtitle.set_max_width_chars(60);
        let titles = vertical(2);
        titles.set_hexpand(true);
        titles.set_valign(gtk::Align::Center);
        titles.append(&label(&gettext("Corner Badge"), &["heading"]));
        titles.append(&subtitle);
        name_for_readers(&self.badge_switch, &gettext("Corner Badge"));
        let header = horizontal(10);
        set_margins(&header, 8, 8, 12);
        header.append(&titles);
        header.append(&self.badge_switch);
        self.badge_glyph_label.set_hexpand(true);
        let chip = horizontal(8);
        chip.append(&self.badge_glyph_label);
        chip.append(&self.badge_choose_button);
        let (corners, buttons) = corner_buttons();
        self.badge_corners = buttons;
        self.badge_details = stacked(&[
            &labelled_row(&gettext("Badge Pictogram"), &chip),
            &labelled_row(&gettext("Corner"), &corners),
            &labelled_row(&gettext("Badge Color"), &self.badge_palette.root),
            &self.badge_size_slider.row,
        ]);
        let card = vertical(0);
        card.add_css_class("card");
        card.append(&header);
        card.append(&self.badge_divider);
        card.append(&self.badge_details);
        card
    }

    fn styles_button(&self) -> gtk::MenuButton {
        let placeholder = gtk::Label::new(Some(&gettext("No saved styles yet")));
        placeholder.add_css_class("dim-label");
        set_margins(&placeholder, 12, 12, 0);
        self.styles_list.set_placeholder(Some(&placeholder));
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(240)
            .min_content_width(260)
            .child(&self.styles_list)
            .build();
        let content = vertical(6);
        set_margins(&content, 6, 6, 6);
        content.append(&scrolled);
        content.append(&self.save_style_button);
        self.styles_popover.set_child(Some(&content));
        gtk::MenuButton::builder()
            .label(gettext("Styles"))
            .popover(&self.styles_popover)
            .direction(gtk::ArrowType::Up)
            .build()
    }

    fn action_buttons(&self) -> gtk::Box {
        self.remove_button.set_halign(gtk::Align::Start);
        self.remove_button.add_css_class("destructive-action");
        self.remove_button.add_css_class("flat");
        self.apply_button.add_css_class("suggested-action");
        let group = adw::WrapBox::builder()
            .child_spacing(8)
            .line_spacing(8)
            .align(1.0)
            .hexpand(true)
            .build();
        group.append(&self.styles_button());
        group.append(&self.reset_button);
        group.append(&self.apply_button);
        let buttons = horizontal(8);
        buttons.append(&self.remove_button);
        buttons.append(&group);
        buttons
    }

    fn connect(self: &Rc<Self>) {
        let sending = [
            (&self.choose_button, Event::ChooseGlyph),
            (&self.badge_choose_button, Event::ChooseBadgeGlyph),
            (&self.browse_button, Event::BrowseGlyph),
            (&self.apply_button, Event::Apply),
            (&self.remove_button, Event::Remove),
        ];
        for (button, event) in sending {
            button.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.send(event.clone())
            ));
        }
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
            move |_| this.replace_draft(Draft::without_glyph)
        ));
        self.reset_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.replace_draft(Draft::with_default_appearance)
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
        self.badge_switch.connect_active_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |switch| this.on_badge_switch(switch.is_active())
        ));
        for (corner, button) in &self.badge_corners {
            let corner = *corner;
            button.connect_toggled(clone!(
                #[weak(rename_to = this)]
                self,
                move |button| {
                    if button.is_active() {
                        this.update(|draft| draft.badge_corner = corner.to_owned());
                    }
                }
            ));
        }
        self.connect_gestures();
        self.connect_wide_layout();
    }

    fn connect_gestures(self: &Rc<Self>) {
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _| {
                let draft = this.draft();
                let movable = draft.filter(Draft::has_glyph);
                this.drag_origin
                    .set(movable.map(|draft| (draft.offset_x, draft.offset_y)));
                this.big.set_cursor_from_name(Some("grabbing"));
            }
        ));
        drag.connect_drag_update(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, dx, dy| {
                let Some((x, y)) = this.drag_origin.get() else {
                    return;
                };
                let side = f64::from(this.preview_size.get());
                let moved = |start, by| snapped(start + by / side, -MAX_OFFSET, MAX_OFFSET);
                this.update_directly(|draft| {
                    draft.offset_x = moved(x, dx);
                    draft.offset_y = moved(y, dy);
                });
            }
        ));
        drag.connect_drag_end(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _| {
                this.drag_origin.set(None);
                this.big.set_cursor_from_name(Some("grab"));
            }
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

    fn connect_wide_layout(self: &Rc<Self>) {
        let bin = self.root.last_child().and_downcast::<adw::BreakpointBin>();
        let (Some(bin), Some(wide)) = (bin, breakpoint(WIDE_CONDITION)) else {
            return;
        };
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
        bin.add_breakpoint(wide);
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
        self.loading.set(true);
        self.status.set(shown.status.unwrap_or(Status::Ok));
        self.name_label.set_text(&folder_name(&draft.folder));
        self.path_label.set_text(&display_path(&draft.folder));
        self.path_label
            .set_tooltip_text(Some(&folder_tooltip(&draft.folder)));
        self.draft.replace(Some(draft.clone()));
        self.show_draft(&draft);
        self.banner.set_title(shown.banner.unwrap_or_default());
        self.banner.set_button_label(shown.banner_action);
        self.banner.set_revealed(shown.banner.is_some());
        self.apply_button.set_label(&gettext("Apply"));
        let remove = gettext("Remove Icon");
        self.remove_button
            .set_label(shown.remove_label.unwrap_or(&remove));
        self.remove_button
            .set_visible(shown.existing || shown.remove_label.is_some());
        set_class(&self.remove_button, "destructive-action", shown.existing);
        self.loading.set(false);
        self.refresh_actions();
    }

    pub fn show_batch(&self, names: &[String], removable: usize) {
        let count = names.len();
        self.name_label
            .set_text(&count_text("%d folder", "%d folders", count));
        self.path_label.set_text(&names.join(", "));
        self.path_label.set_tooltip_text(Some(&names.join("\n")));
        self.apply_button.set_label(&count_text(
            "Apply to %d Folder",
            "Apply to %d Folders",
            count,
        ));
        self.remove_button.set_label(&if removable > 0 {
            count_text("Remove %d Icon", "Remove %d Icons", removable)
        } else {
            gettext("Remove Icon")
        });
        self.remove_button.add_css_class("destructive-action");
        self.remove_button.set_visible(removable > 0);
    }

    fn icon_name(&self, name: &str) -> String {
        (self.icon_sets)().display_name(name, Language::current())
    }

    fn glyph_text(&self, draft: &Draft) -> String {
        let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        if let Some(name) = filled(&draft.glyph_name) {
            return self.icon_name(&name);
        }
        if let Some(file) = filled(&draft.glyph_file) {
            return folder_name(Path::new(&file));
        }
        match filled(&draft.glyph_text) {
            Some(text) => format!("“{text}”"),
            None => gettext("No pictogram chosen"),
        }
    }

    fn show_draft(&self, draft: &Draft) {
        self.glyph_label.set_text(&self.glyph_text(draft));
        let text = draft.glyph_text.as_deref().unwrap_or_default();
        if self.text_row.text() != text {
            self.text_row.set_text(text);
        }
        self.tint_row.set_active(draft.tint);
        self.tint_row.set_sensitive(draft.glyph_file.is_some());
        self.folder_tint_palette
            .set_state(draft.folder_tint_mode, &draft.folder_tint);
        self.color_palette.set_state(draft.color_mode, &draft.color);
        self.show_badge(draft);
        self.show_sliders(draft);
    }

    fn show_badge(&self, draft: &Draft) {
        self.badge_switch.set_active(draft.badge_on);
        self.badge_glyph_label.set_text(&match &draft.badge_glyph {
            Some(name) => self.icon_name(name),
            None => gettext("No pictogram chosen"),
        });
        self.badge_palette
            .set_state(ColorMode::Custom, &draft.badge_color);
        let mut corners = self.badge_corners.iter();
        if let Some((_, button)) = corners.find(|(corner, _)| *corner == draft.badge_corner) {
            button.set_active(true);
        }
        self.badge_size_slider
            .set_value(to_percent(draft.badge_size));
        self.badge_details.set_visible(draft.badge_on);
        self.badge_divider.set_visible(draft.badge_on);
    }

    fn show_sliders(&self, draft: &Draft) {
        self.size_slider.set_value(to_percent(draft.size));
        self.x_slider.set_value(to_percent(draft.offset_x));
        self.y_slider.set_value(to_percent(draft.offset_y));
    }

    pub fn show(&self, draft: Draft) {
        self.loading.set(true);
        self.draft.replace(Some(draft.clone()));
        self.show_draft(&draft);
        self.loading.set(false);
        self.emit_change();
    }

    fn replace_draft(&self, change: fn(&Draft) -> Draft) {
        if let Some(draft) = self.draft() {
            self.show(change(&draft));
        }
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
        for suggestion in suggestions {
            let image = gtk::Image::from_paintable(Some(&suggestion.paintable));
            image.set_pixel_size(SUGGESTION_SIZE);
            let button = with_classes(
                gtk::Button::builder()
                    .tooltip_text(&suggestion.label)
                    .child(&image)
                    .build(),
                &["flat"],
            );
            name_for_readers(&button, &suggestion.label);
            let name = suggestion.name.clone();
            button.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.send(Event::PickSuggestion(name.clone()))
            ));
            self.suggestions_box.append(&button);
        }
        self.suggestions_row.set_visible(!suggestions.is_empty());
    }

    pub fn set_preview(&self, big: Option<&gdk::Texture>, small: &[gdk::Texture], note: &str) {
        self.big.set_paintable(big);
        for (index, picture) in self.small_pictures.iter().enumerate() {
            picture.set_paintable(small.get(index));
        }
        self.preview_note.set_text(note);
    }

    pub fn set_blocked(&self, blocked: bool) {
        self.blocked.set(blocked);
        self.refresh_actions();
    }

    fn refresh_actions(&self) {
        let draft = self.draft.borrow();
        let is = |check: fn(&Draft) -> bool| draft.as_ref().is_some_and(check);
        let usable = self.status.get() != Status::FolderMissing && !self.blocked.get();
        self.apply_button
            .set_sensitive(usable && is(Draft::is_ready));
        self.clear_glyph_button.set_sensitive(is(Draft::has_glyph));
        self.reset_button
            .set_sensitive(is(|draft| !draft.has_default_appearance()));
    }

    fn emit_change(&self) {
        self.refresh_actions();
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

    fn on_text_changed(&self, entry: &gtk::Entry) {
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
        self.glyph_label.set_text(&self.glyph_text(&draft));
        self.tint_row.set_sensitive(false);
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
        self.loading.set(false);
        self.emit_change();
    }
}

fn action_bar(manager_name: &str, buttons: &gtk::Box) -> gtk::Box {
    let hint = fill(
        &gettext("After applying, press F5 in %s if the icon does not show up."),
        &[("%s", manager_name)],
    );
    let bar = vertical(6);
    set_margins(&bar, 6, 10, 16);
    bar.add_css_class("toolbar");
    bar.append(&wrapped_label(&hint, &["caption", "dim-label"]));
    bar.append(buttons);
    bar
}

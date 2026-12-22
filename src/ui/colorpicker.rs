use std::cell::Cell;
use std::f64::consts::TAU;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{cairo, gdk};

use crate::color::{Rgb, is_hex_color, parse_hex};
use crate::i18n::gettext;
use crate::ui::hsv::{Hsv, hex_of, hsv_of, hsv_to_rgb, normalized_hex};
use crate::ui::palette::DEFAULT_CUSTOM;
use crate::ui::widgets::{
    choice_header, horizontal, keep_until_closed, label, name_for_readers, set_margins, vertical,
};

const HUE_STEP: f64 = 4.0 / 360.0;
const HUE_STEP_FAST: f64 = 20.0 / 360.0;
const PLANE_STEP: f64 = 0.02;
const PLANE_STEP_FAST: f64 = 0.1;
const LAST_HUE: f64 = 0.999_999;
const KNOB_RADIUS: f64 = 10.0;
const HUE_HEIGHT: i32 = 26;
const PLANE_WIDTH: i32 = 300;
const PLANE_HEIGHT: i32 = 246;
const EDGE_OPACITY: f64 = 0.4;

type Drawn = Result<(), cairo::Error>;
type OnChosen = Box<dyn Fn(&str)>;

#[derive(Debug)]
pub struct ColorPicker {
    pub dialog: adw::Dialog,
    original: String,
    hsv: Cell<Hsv>,
    plane: gtk::DrawingArea,
    hue: gtk::DrawingArea,
    compare: gtk::DrawingArea,
    entry: gtk::Entry,
    error: gtk::Label,
}

fn color_of(hex: &str) -> Rgb {
    parse_hex(hex).unwrap_or_default()
}

fn draw_knob(context: &cairo::Context, x: f64, y: f64, fill: Rgb) -> Drawn {
    context.arc(x, y, KNOB_RADIUS, 0.0, TAU);
    context.set_source_rgb(fill.0, fill.1, fill.2);
    context.fill_preserve()?;
    context.set_line_width(3.0);
    context.set_source_rgb(1.0, 1.0, 1.0);
    context.stroke_preserve()?;
    context.set_line_width(1.0);
    context.set_source_rgba(0.0, 0.0, 0.0, EDGE_OPACITY);
    context.stroke()
}

fn fill_with(context: &cairo::Context, source: &cairo::Gradient, width: f64, height: f64) -> Drawn {
    context.rectangle(0.0, 0.0, width, height);
    context.set_source(source)?;
    context.fill()
}

fn connect_pointer(area: &gtk::DrawingArea, moved: impl Fn(f64, f64) + 'static) {
    let moved = Rc::new(clone!(
        #[weak]
        area,
        move |x: f64, y: f64| {
            let share =
                |position: f64, length: i32| (position / f64::from(length.max(1))).clamp(0.0, 1.0);
            moved(share(x, area.width()), share(y, area.height()));
        }
    ));
    let drag = gtk::GestureDrag::builder()
        .button(gdk::BUTTON_PRIMARY)
        .build();
    drag.connect_drag_begin(clone!(
        #[strong]
        moved,
        #[weak]
        area,
        move |_, x, y| {
            area.grab_focus();
            moved(x, y);
        }
    ));
    drag.connect_drag_update(move |gesture, dx, dy| {
        if let Some((x, y)) = gesture.start_point() {
            moved(x + dx, y + dy);
        }
    });
    area.add_controller(drag);
}

fn connect_arrows(area: &gtk::DrawingArea, moved: impl Fn(f64, f64, bool) + 'static) {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let (dx, dy) = match key {
            gdk::Key::Left => (-1.0, 0.0),
            gdk::Key::Right => (1.0, 0.0),
            gdk::Key::Up => (0.0, -1.0),
            gdk::Key::Down => (0.0, 1.0),
            _ => return glib::Propagation::Proceed,
        };
        moved(dx, dy, state.contains(gdk::ModifierType::SHIFT_MASK));
        glib::Propagation::Stop
    });
    area.add_controller(keys);
}

fn drag_area(width: i32, height: i32, name: &str) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .focusable(true)
        .content_width(width)
        .content_height(height)
        .hexpand(true)
        .build();
    name_for_readers(&area, name);
    area
}

impl ColorPicker {
    pub fn new(current: &str, on_chosen: OnChosen) -> Rc<Self> {
        let original = if is_hex_color(current) {
            current
        } else {
            DEFAULT_CUSTOM
        };
        let dialog = adw::Dialog::builder()
            .title(gettext("Custom Color"))
            .content_width(400)
            .build();
        let (header, choose) = choice_header(&dialog, &gettext("Choose"), &gettext("Cancel"));
        let picker = Rc::new(Self {
            hsv: Cell::new(hsv_of(original)),
            original: original.to_owned(),
            plane: drag_area(
                PLANE_WIDTH,
                PLANE_HEIGHT,
                &gettext("Saturation and brightness: use the arrow keys"),
            ),
            hue: drag_area(0, HUE_HEIGHT, &gettext("Hue")),
            compare: gtk::DrawingArea::builder()
                .content_width(92)
                .content_height(36)
                .valign(gtk::Align::Center)
                .tooltip_text(gettext("Previous color and new color"))
                .build(),
            entry: gtk::Entry::builder()
                .max_length(7)
                .hexpand(true)
                .valign(gtk::Align::Center)
                .css_classes(["numeric"])
                .build(),
            error: label("", &["caption", "error"]),
            dialog,
        });
        picker.build(&header, &choose);
        picker.connect(&choose, on_chosen);
        picker.show_entry();
        keep_until_closed(&picker.dialog, &picker);
        picker
    }

    fn build(&self, header: &adw::HeaderBar, choose: &gtk::Button) {
        name_for_readers(&self.entry, &gettext("Hexadecimal code of the color"));
        self.error.set_visible(false);
        let bottom = horizontal(10);
        bottom.append(&self.compare);
        bottom.append(&self.entry);
        let content = vertical(14);
        set_margins(&content, 8, 16, 16);
        content.append(&self.plane);
        content.append(&self.hue);
        content.append(&bottom);
        content.append(&self.error);
        let view = adw::ToolbarView::new();
        view.add_top_bar(header);
        view.set_content(Some(&content));
        self.dialog.set_child(Some(&view));
        self.dialog.set_default_widget(Some(choose));
        self.dialog.set_focus(Some(&self.plane));
    }

    fn connect(self: &Rc<Self>, choose: &gtk::Button, on_chosen: OnChosen) {
        connect_pointer(
            &self.plane,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |x, y| this.change((this.hsv.get().0, x, 1.0 - y))
            ),
        );
        connect_arrows(
            &self.plane,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |dx, dy, fast| {
                    let step = if fast { PLANE_STEP_FAST } else { PLANE_STEP };
                    let (hue, saturation, value) = this.hsv.get();
                    let moved = |start: f64, by: f64| (start + by * step).clamp(0.0, 1.0);
                    this.change((hue, moved(saturation, dx), moved(value, -dy)));
                }
            ),
        );
        connect_pointer(
            &self.hue,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |x, _| {
                    let (_, saturation, value) = this.hsv.get();
                    this.change((x.min(LAST_HUE), saturation, value));
                }
            ),
        );
        connect_arrows(
            &self.hue,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |dx, dy, fast| {
                    let step = if fast { HUE_STEP_FAST } else { HUE_STEP };
                    let (hue, saturation, value) = this.hsv.get();
                    let hue = (hue + (dx - dy) * step).rem_euclid(1.0);
                    this.change((hue, saturation, value));
                }
            ),
        );
        self.connect_drawing();
        self.entry.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.commit_entry();
            }
        ));
        let leaving = gtk::EventControllerFocus::new();
        leaving.connect_leave(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.commit_entry();
            }
        ));
        self.entry.add_controller(leaving);
        choose.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                if this.commit_entry() {
                    let chosen = this.hex();
                    this.dialog.close();
                    on_chosen(&chosen);
                }
            }
        ));
    }

    fn connect_drawing(self: &Rc<Self>) {
        let draw = |area: &gtk::DrawingArea,
                    paint: fn(&Self, &cairo::Context, f64, f64) -> Drawn| {
            area.set_draw_func(clone!(
                #[weak(rename_to = this)]
                self,
                move |_, context, width, height| {
                    let _ = paint(&this, context, f64::from(width), f64::from(height));
                }
            ));
        };
        draw(&self.plane, Self::draw_plane);
        draw(&self.hue, Self::draw_hue);
        draw(&self.compare, Self::draw_compare);
    }

    pub fn hex(&self) -> String {
        hex_of(self.hsv.get())
    }

    fn change(&self, hsv: Hsv) {
        self.hsv.set(hsv);
        self.show_entry();
        for area in [&self.plane, &self.hue, &self.compare] {
            area.queue_draw();
        }
    }

    fn commit_entry(&self) -> bool {
        if let Some(color) = normalized_hex(&self.entry.text()) {
            if color != self.hex() {
                self.change(hsv_of(&color));
            } else {
                self.show_entry();
            }
            return true;
        }
        self.error
            .set_label(&gettext("Invalid code: expected #RRGGBB."));
        self.error.set_visible(true);
        self.entry.add_css_class("error");
        false
    }

    fn show_entry(&self) {
        self.error.set_label("");
        self.error.set_visible(false);
        self.entry.remove_css_class("error");
        let hex = self.hex();
        if self.entry.text() != hex {
            self.entry.set_text(&hex);
        }
    }

    fn draw_plane(&self, context: &cairo::Context, width: f64, height: f64) -> Drawn {
        let (hue, saturation, value) = self.hsv.get();
        let base = hsv_to_rgb((hue, 1.0, 1.0));
        let across = cairo::LinearGradient::new(0.0, 0.0, width, 0.0);
        across.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
        across.add_color_stop_rgb(1.0, base.0, base.1, base.2);
        fill_with(context, &across, width, height)?;
        let down = cairo::LinearGradient::new(0.0, 0.0, 0.0, height);
        down.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
        down.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 1.0);
        fill_with(context, &down, width, height)?;
        let color = color_of(&self.hex());
        draw_knob(context, saturation * width, (1.0 - value) * height, color)
    }

    fn draw_hue(&self, context: &cairo::Context, width: f64, height: f64) -> Drawn {
        let gradient = cairo::LinearGradient::new(0.0, 0.0, width, 0.0);
        for index in 0..7 {
            let position = f64::from(index) / 6.0;
            let color = hsv_to_rgb((position.min(LAST_HUE), 1.0, 1.0));
            gradient.add_color_stop_rgb(position, color.0, color.1, color.2);
        }
        fill_with(context, &gradient, width, height)?;
        let hue = self.hsv.get().0;
        let position = (hue * width).max(KNOB_RADIUS).min(width - KNOB_RADIUS);
        draw_knob(context, position, height / 2.0, hsv_to_rgb((hue, 1.0, 1.0)))
    }

    fn draw_compare(&self, context: &cairo::Context, width: f64, height: f64) -> Drawn {
        let half = width / 2.0;
        for (start, color) in [(0.0, self.original.as_str()), (half, self.hex().as_str())] {
            let color = color_of(color);
            context.rectangle(start, 0.0, half, height);
            context.set_source_rgb(color.0, color.1, color.2);
            context.fill()?;
        }
        context.rectangle(0.5, 0.5, width - 1.0, height - 1.0);
        context.set_source_rgba(0.0, 0.0, 0.0, EDGE_OPACITY);
        context.set_line_width(1.0);
        context.stroke()
    }
}

pub fn choose_color(parent: &impl IsA<gtk::Widget>, current: &str, on_chosen: OnChosen) {
    ColorPicker::new(current, on_chosen)
        .dialog
        .present(Some(parent));
}

use std::rc::Rc;

use gtk::glib::{self, clone};
use gtk::prelude::*;

use crate::ui::format::{number_text, parse_percent};
use crate::ui::widgets::{horizontal, name_for_readers, set_margins, wrapped_label};

const LABEL_WIDTH: i32 = 9;
const LABEL_LIMIT: i32 = 12;

const STEP: f64 = 0.5;
const PAGE: f64 = 5.0;

#[derive(Debug)]
pub struct Slider {
    pub row: gtk::Box,
    pub adjustment: gtk::Adjustment,
    entry: gtk::Entry,
}

impl Slider {
    pub fn new(
        title: &str,
        (lower, upper): (f64, f64),
        value: f64,
        marked: bool,
        on_changed: impl Fn(f64) + 'static,
    ) -> Rc<Self> {
        let heading = wrapped_label(title, &[]);
        heading.set_width_chars(LABEL_WIDTH);
        heading.set_max_width_chars(LABEL_LIMIT);
        let adjustment = gtk::Adjustment::new(value, lower, upper, STEP, PAGE, 0.0);
        let scale = gtk::Scale::builder()
            .orientation(gtk::Orientation::Horizontal)
            .adjustment(&adjustment)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .digits(1)
            .draw_value(false)
            .build();
        name_for_readers(&scale, title);
        if marked {
            scale.add_mark(0.0, gtk::PositionType::Bottom, None);
        }
        let entry = gtk::Entry::builder()
            .width_chars(5)
            .max_width_chars(6)
            .max_length(8)
            .xalign(1.0)
            .input_purpose(gtk::InputPurpose::Number)
            .valign(gtk::Align::Center)
            .css_classes(["numeric"])
            .build();
        name_for_readers(&entry, title);
        let unit = gtk::Label::new(Some("%"));
        unit.add_css_class("dim-label");
        let row = horizontal(10);
        set_margins(&row, 8, 8, 12);
        row.append(&heading);
        row.append(&scale);
        row.append(&entry);
        row.append(&unit);
        let slider = Rc::new(Self {
            row,
            adjustment,
            entry,
        });
        slider.show();
        slider.connect(on_changed);
        slider
    }

    fn connect(self: &Rc<Self>, on_changed: impl Fn(f64) + 'static) {
        self.entry.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.commit()
        ));
        let leaving = gtk::EventControllerFocus::new();
        leaving.connect_leave(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.commit()
        ));
        self.entry.add_controller(leaving);
        self.adjustment.connect_value_changed(clone!(
            #[weak(rename_to = this)]
            self,
            move |adjustment| {
                this.show();
                let value = adjustment.value();
                let rounded = (value / STEP).round_ties_even() * STEP;
                if rounded == value {
                    on_changed(value);
                } else {
                    adjustment.set_value(rounded);
                }
            }
        ));
    }

    fn show(&self) {
        let text = number_text(self.adjustment.value());
        if self.entry.text() != text {
            self.entry.set_text(&text);
        }
    }

    fn commit(&self) {
        if let Some(value) = parse_percent(&self.entry.text()) {
            let (lower, upper) = (self.adjustment.lower(), self.adjustment.upper());
            self.adjustment.set_value(value.max(lower).min(upper));
        }
        self.show();
    }

    pub fn set_value(&self, value: f64) {
        self.adjustment.set_value(value);
    }
}

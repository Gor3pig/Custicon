use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{accessible, pango};

pub fn horizontal(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

pub fn vertical(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn set_margins(widget: &impl IsA<gtk::Widget>, top: i32, bottom: i32, sides: i32) {
    widget.set_margin_top(top);
    widget.set_margin_bottom(bottom);
    widget.set_margin_start(sides);
    widget.set_margin_end(sides);
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    for class in classes {
        label.add_css_class(class);
    }
    label
}

pub fn wrapped_label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = label(text, classes);
    label.set_wrap(true);
    label
}

pub fn short_label(classes: &[&str], ellipsize: pango::EllipsizeMode) -> gtk::Label {
    let label = label("", classes);
    label.set_ellipsize(ellipsize);
    label
}

pub fn name_for_readers(widget: &impl IsA<gtk::Widget>, name: &str) {
    let widget: &gtk::Widget = widget.upcast_ref();
    widget.update_property(&[accessible::Property::Label(name)]);
}

pub fn with_classes<W: IsA<gtk::Widget>>(widget: W, classes: &[&str]) -> W {
    for class in classes {
        widget.add_css_class(class);
    }
    widget
}

pub fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, wanted: bool) {
    if wanted {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

pub fn vertical_scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(child)
        .build()
}

pub fn row_of(child: &impl IsA<gtk::Widget>) -> adw::PreferencesRow {
    adw::PreferencesRow::builder()
        .activatable(false)
        .focusable(false)
        .child(child)
        .build()
}

pub fn group(title: &str, rows: &[&gtk::Widget]) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).build();
    for row in rows {
        group.add(*row);
    }
    group
}

pub fn children(parent: &impl IsA<gtk::Widget>) -> Vec<gtk::Widget> {
    std::iter::successors(parent.first_child(), |child| child.next_sibling()).collect()
}

pub fn breakpoint(condition: &str) -> Option<adw::Breakpoint> {
    let condition = adw::BreakpointCondition::parse(condition).ok()?;
    Some(adw::Breakpoint::new(condition))
}

pub fn keep_until_closed<T: 'static>(dialog: &impl IsA<adw::Dialog>, content: &Rc<T>) {
    let kept = RefCell::new(Some(Rc::clone(content)));
    dialog.connect_closed(move |_| drop(kept.take()));
}

pub fn choice_header(
    dialog: &adw::Dialog,
    choose_label: &str,
    cancel_label: &str,
) -> (adw::HeaderBar, gtk::Button) {
    let header = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(false)
        .build();
    let cancel = gtk::Button::with_label(cancel_label);
    let closing = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = closing.upgrade() {
            dialog.close();
        }
    });
    header.pack_start(&cancel);
    let choose = gtk::Button::with_label(choose_label);
    choose.add_css_class("suggested-action");
    header.pack_end(&choose);
    (header, choose)
}

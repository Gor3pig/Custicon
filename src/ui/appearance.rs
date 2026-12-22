use adw::prelude::*;

use crate::i18n::gettext;
use crate::preferences::ColorScheme;
use crate::ui::style;
use crate::ui::widgets::{horizontal, name_for_readers, set_margins, vertical};

const ACTION_NAME: &str = "win.color-scheme";

pub fn apply_color_scheme(scheme: ColorScheme) {
    adw::StyleManager::default().set_color_scheme(match scheme {
        ColorScheme::System => adw::ColorScheme::Default,
        ColorScheme::Light => adw::ColorScheme::ForceLight,
        ColorScheme::Dark => adw::ColorScheme::ForceDark,
    });
}

pub fn theme_chips() -> gtk::Box {
    style::ensure();
    let chips = horizontal(22);
    chips.set_halign(gtk::Align::Center);
    set_margins(&chips, 10, 6, 12);
    let choices = [
        (ColorScheme::System, gettext("System")),
        (ColorScheme::Light, gettext("Light")),
        (ColorScheme::Dark, gettext("Dark")),
    ];
    for (scheme, title) in choices {
        let class = format!("theme-chip-{}", scheme.name());
        let button = gtk::ToggleButton::builder()
            .action_name(ACTION_NAME)
            .action_target(&scheme.name().to_variant())
            .tooltip_text(&title)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        button.add_css_class("theme-chip");
        button.add_css_class(&class);
        name_for_readers(&button, &title);
        let caption = gtk::Label::new(Some(&title));
        caption.add_css_class("caption");
        let column = vertical(6);
        column.set_halign(gtk::Align::Center);
        column.append(&button);
        column.append(&caption);
        chips.append(&column);
    }
    chips
}

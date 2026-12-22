use gio::glib::prelude::*;
use gio::glib::{Variant, VariantTy};
use gio::{BusType, Cancellable, DBusCallFlags};

use crate::color::format_hex;

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const KDE_PATTERN: &str = "org.kde.kdeglobals.*";
const DEFAULT_TIMEOUT: i32 = -1;

fn call(method: &str, parameters: &Variant, reply: &str) -> Option<Variant> {
    gio::bus_get_sync(BusType::Session, Cancellable::NONE)
        .and_then(|bus| {
            bus.call_sync(
                Some(NAME),
                PATH,
                SETTINGS,
                method,
                Some(parameters),
                VariantTy::new(reply).ok(),
                DBusCallFlags::NONE,
                DEFAULT_TIMEOUT,
                Cancellable::NONE,
            )
        })
        .ok()
}

fn read_setting(namespace: &str, key: &str) -> Option<Variant> {
    let reply = call("Read", &(namespace, key).to_variant(), "(v)")?;
    let value = reply.child_value(0).as_variant()?;
    if value.type_() == VariantTy::VARIANT {
        return value.as_variant();
    }
    Some(value)
}

pub fn icon_theme() -> Option<String> {
    read_setting("org.gnome.desktop.interface", "icon-theme")?.get()
}

pub fn kde_icon_theme() -> Option<String> {
    read_setting("org.kde.kdeglobals.Icons", "Theme")?
        .get::<String>()
        .filter(|name| !name.is_empty())
}

pub fn accent_color() -> Option<String> {
    let channels: (f64, f64, f64) =
        read_setting("org.freedesktop.appearance", "accent-color")?.get()?;
    let channels = [channels.0, channels.1, channels.2];
    channels
        .iter()
        .all(|channel| (0.0..=1.0).contains(channel))
        .then(|| format_hex(channels.into()))
}

pub fn has_kde() -> bool {
    call("ReadAll", &(vec![KDE_PATTERN],).to_variant(), "(a{sa{sv}})")
        .is_some_and(|reply| reply.child_value(0).n_children() > 0)
}

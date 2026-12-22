mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

use custicon::environment::Desktop;
use custicon::portal;
use custicon::themes::{DEFAULT_ACCENT, active_icon_theme, system_accent_color};
use gio::glib::prelude::*;
use gio::glib::{self, Variant};
use gio::{Cancellable, DBusConnection, DBusConnectionFlags, DBusNodeInfo};
use support::TestResult;

const INTERFACE: &str = "<node><interface name='org.freedesktop.portal.Settings'>\
<method name='Read'><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='v' direction='out'/></method>\
<method name='ReadAll'><arg type='as' direction='in'/><arg type='a{sa{sv}}' direction='out'/></method>\
</interface></node>";

type Settings = Arc<Mutex<HashMap<String, Variant>>>;
type Group = HashMap<String, Variant>;

fn serve(
    address: &str,
    settings: Settings,
    ready: &mpsc::Sender<glib::MainLoop>,
) -> Result<(), Box<dyn std::error::Error>> {
    let context = glib::MainContext::new();
    context.with_thread_default(|| {
        let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT
            | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let bus = DBusConnection::for_address_sync(address, flags, None, Cancellable::NONE)?;
        let node = DBusNodeInfo::for_xml(INTERFACE)?;
        let interface = node
            .lookup_interface("org.freedesktop.portal.Settings")
            .ok_or("interface")?;
        bus.register_object("/org/freedesktop/portal/desktop", &interface)
            .method_call(move |_, _, _, _, method, parameters, invocation| {
                let Ok(settings) = settings.lock() else {
                    return;
                };
                if method == "ReadAll" {
                    let kde: HashMap<String, Group> = settings
                        .iter()
                        .filter(|(name, _)| name.starts_with("org.kde.kdeglobals"))
                        .map(|(name, value)| (name.clone(), [(name.clone(), value.clone())].into()))
                        .collect();
                    invocation.return_value(Some(&(kde,).to_variant()));
                    return;
                }
                let name: Option<(String, String)> = parameters.get();
                let name = name.map(|(space, key)| format!("{space}.{key}"));
                match name.and_then(|name| settings.get(&name).cloned()) {
                    Some(value) => invocation
                        .return_value(Some(&Variant::tuple_from_iter([value.to_variant()]))),
                    None => invocation.return_dbus_error("org.example.NotFound", "not found"),
                }
            })
            .build()?;
        bus.call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&("org.freedesktop.portal.Desktop", 0_u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
            Cancellable::NONE,
        )?;
        let main_loop = glib::MainLoop::new(Some(&context), false);
        ready.send(main_loop.clone())?;
        main_loop.run();
        Ok(())
    })?
}

#[test]
fn settings_are_read_from_the_portal() -> TestResult {
    let on_path = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("dbus-daemon").exists()));
    if !on_path {
        return Ok(());
    }
    let server = gio::TestDBus::new(gio::TestDBusFlags::NONE);
    server.up();
    let address = server.bus_address().ok_or("address")?.to_string();
    let gnome = Desktop::with_known("GNOME", false, None);
    let kde = Desktop::with_known("KDE", false, None);
    assert_eq!((portal::icon_theme(), portal::accent_color()), (None, None));
    assert_eq!(system_accent_color(), DEFAULT_ACCENT);
    assert!(!portal::has_kde());
    let settings = Settings::default();
    let shared = Arc::clone(&settings);
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        serve(&address, shared, &sender).map_err(|error| error.to_string())
    });
    let main_loop = receiver.recv()?;
    let set = |name: &str, value: Variant| -> TestResult {
        let mut values = settings.lock().map_err(|error| error.to_string())?;
        values.insert(name.to_owned(), value);
        Ok(())
    };
    let theme = "org.gnome.desktop.interface.icon-theme";
    set(theme, "Papirus".to_variant())?;
    assert_eq!(active_icon_theme(&gnome), "Papirus");
    set(theme, "Boxed".to_variant().to_variant())?;
    assert_eq!(portal::icon_theme().as_deref(), Some("Boxed"));
    set(theme, 3.to_variant())?;
    assert_eq!(portal::icon_theme(), None);
    let accent = "org.freedesktop.appearance.accent-color";
    set(accent, (1.0, 0.5, 0.0).to_variant())?;
    assert_eq!(portal::accent_color().as_deref(), Some("#ff8000"));
    for unusable in [(1.1, 0.0, 0.0), (0.0, -0.1, 0.0), (0.0, 0.0, f64::NAN)] {
        set(accent, unusable.to_variant())?;
        assert_eq!(portal::accent_color(), None, "{unusable:?}");
    }
    set(accent, "blue".to_variant())?;
    assert_eq!(system_accent_color(), DEFAULT_ACCENT);
    assert!(!portal::has_kde());
    set("org.kde.kdeglobals.Icons.Theme", "breeze-dark".to_variant())?;
    assert!(portal::has_kde());
    assert_eq!(active_icon_theme(&kde), "breeze-dark");
    set("org.kde.kdeglobals.Icons.Theme", "".to_variant())?;
    assert_eq!(portal::kde_icon_theme(), None);
    main_loop.quit();
    worker.join().map_err(|_| "the portal thread stopped")??;
    server.stop();
    Ok(())
}

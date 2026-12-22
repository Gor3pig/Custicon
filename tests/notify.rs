mod support;

use std::path::Path;

use custicon::dotdirectory;
use gio::{Cancellable, DBusConnection, DBusConnectionFlags, DBusSignalFlags, glib};
use support::TestResult;

#[test]
fn the_file_manager_is_told_about_the_folder_and_its_file() -> TestResult {
    let on_path = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("dbus-daemon").exists()));
    if !on_path {
        return Ok(());
    }
    let server = gio::TestDBus::new(gio::TestDBusFlags::NONE);
    server.up();
    let address = server.bus_address().ok_or("address")?;
    let context = glib::MainContext::new();
    let received = context.with_thread_default(|| -> std::result::Result<_, glib::Error> {
        let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT
            | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let listener = DBusConnection::for_address_sync(&address, flags, None, Cancellable::NONE)?;
        let (sender, receiver) = std::sync::mpsc::channel();
        let subscription = listener.subscribe_to_signal(
            None,
            Some("org.kde.KDirNotify"),
            Some("FilesChanged"),
            Some("/"),
            None,
            DBusSignalFlags::NONE,
            move |signal| {
                let _ = sender.send(signal.parameters.get::<(Vec<String>,)>());
            },
        );
        let ping = || {
            listener.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetId",
                None,
                None,
                gio::DBusCallFlags::NONE,
                5000,
                Cancellable::NONE,
            )
        };
        ping()?;
        assert!(dotdirectory::notify(Path::new("/a é")));
        ping()?;
        while context.iteration(false) {}
        drop(subscription);
        Ok(receiver.try_iter().collect::<Vec<_>>())
    })??;
    let expected = ["file:///a%20%C3%A9", "file:///a%20%C3%A9/.directory"];
    assert_eq!(received, [Some((expected.map(str::to_owned).to_vec(),))]);
    server.stop();
    Ok(())
}

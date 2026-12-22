use std::cell::Cell;
use std::error::Error;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio, graphene, gsk};

use crate::app::{App, error_window, service_in};
use crate::config::resources;
use crate::environment::Desktop;
use crate::error::CusticonError;
use crate::iconsets::PHOSPHOR;
use crate::metadata::write_custom_icon;
use crate::reports::{RegenerationReport, RestoreReport, Status};
use crate::service::Service;
use crate::settings::Settings;
use crate::ui::draft::Draft;
use crate::ui::palette::Swatch;
use crate::ui::window::{MainWindow, Pictogram};

type Outcome<T> = Result<T, Box<dyn Error>>;

const SCREENS: [&str; 44] = [
    "removed",
    "folder",
    "styles",
    "letters",
    "file",
    "waiting",
    "progress",
    "shortcuts",
    "narrowlist",
    "narrowpicker",
    "narrowchoosing",
    "narrowdark",
    "main",
    "empty",
    "picker",
    "phosphor",
    "emoji",
    "brands",
    "tint",
    "about",
    "states",
    "report",
    "dark",
    "narrow",
    "confirm",
    "new",
    "toast",
    "batch",
    "choosing",
    "darkpicker",
    "custom",
    "badge",
    "badgeonly",
    "list",
    "repair",
    "sets",
    "setedit",
    "setpicker",
    "starterror",
    "restored",
    "menu",
    "menudark",
    "colorpicker",
    "colorpickerdark",
];
const DIALOG_SCREENS: [&str; 23] = [
    "folder",
    "styles",
    "shortcuts",
    "narrowpicker",
    "removed",
    "repair",
    "sets",
    "setedit",
    "setpicker",
    "darkpicker",
    "picker",
    "phosphor",
    "emoji",
    "brands",
    "about",
    "confirm",
    "report",
    "restored",
    "badge",
    "colorpicker",
    "colorpickerdark",
    "menu",
    "menudark",
];
const DARK_SCREENS: [&str; 5] = [
    "narrowdark",
    "dark",
    "darkpicker",
    "menudark",
    "colorpickerdark",
];
const SETTLE: Duration = Duration::from_millis(1500);
const DIALOG_SETTLE: Duration = Duration::from_millis(3200);
const STEP: Duration = Duration::from_millis(600);
const RETRIES: u32 = 6;
const USER_ICON: &str = "file:///usr/share/icons/Adwaita/scalable/places/folder-documents.svg";
const FOLDERS: [(&str, &str, Option<&str>); 4] = [
    (
        "Projets",
        "applications-engineering-symbolic",
        Some("#33d17a"),
    ),
    ("Musique", "phosphor:music-notes", Some("#9141ac")),
    ("Photos", "phosphor:camera", Some("#e66100")),
    ("Archives", "user-bookmarks-symbolic", None),
];
const SAMPLE_ICONS: [&str; 12] = [
    "star",
    "heart",
    "camera",
    "music-notes",
    "house",
    "lock",
    "book",
    "bell",
    "gear",
    "key",
    "flag",
    "leaf",
];

struct Demo {
    root: PathBuf,
    service: Rc<Service>,
}

fn styled(glyph: Option<&str>, tint: Option<&str>) -> Settings {
    Settings {
        glyph_name: glyph.map(str::to_owned),
        folder_tint: tint.map(str::to_owned),
        ..Settings::default()
    }
}

fn badged(mut settings: Settings, glyph: &str, color: &str) -> Settings {
    settings.badge_glyph = Some(glyph.to_owned());
    settings.badge_color = Some(color.to_owned());
    settings
}

impl Demo {
    fn new(desktop: &Rc<Desktop>) -> Outcome<Self> {
        let root = glib::user_cache_dir().join("custicon-capture/demo");
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir_all(&root)?;
        let service = Rc::new(service_in(&root.join("data"), desktop));
        Ok(Self { root, service })
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn key(&self, name: &str) -> String {
        self.folder(name).to_string_lossy().into_owned()
    }

    fn create(&self, screen: &str) -> Outcome<()> {
        for (name, glyph, tint) in FOLDERS {
            fs::create_dir(self.folder(name))?;
            if screen != "empty" {
                self.service
                    .apply(&self.folder(name), &styled(Some(glyph), tint))?;
            }
        }
        match screen {
            "states" | "report" | "repair" => {
                fs::remove_dir(self.folder("Musique"))?;
                write_custom_icon(&self.folder("Archives"), Some(USER_ICON))?;
            }
            "sets" | "setedit" | "setpicker" => self.add_sample_set()?,
            "list" => self.add_varied_folders()?,
            "new" => fs::create_dir(self.folder("Vidéos"))?,
            "batch" => {
                for folder in self.batch() {
                    fs::create_dir(folder)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn batch(&self) -> [PathBuf; 3] {
        ["Documents", "Téléchargements", "Vidéos"].map(|name| self.folder(name))
    }

    fn add_sample_set(&self) -> Outcome<()> {
        let source = self.folder("icones");
        fs::create_dir(&source)?;
        for name in SAMPLE_ICONS {
            let icon = resources().join(PHOSPHOR).join(format!("{name}.svg"));
            fs::copy(icon, source.join(format!("mon-{name}.svg")))?;
        }
        fs::write(source.join("casse.svg"), "<svg")?;
        self.service.import_set(&source, "Mes icônes")?;
        Ok(())
    }

    fn add_varied_folders(&self) -> Outcome<()> {
        let work = styled(Some("applications-engineering-symbolic"), Some("#33d17a"));
        let work = badged(work, "phosphor:check", "#2190a4");
        self.service.apply(&self.folder("Projets"), &work)?;
        let locked = badged(Settings::default(), "phosphor:lock", "#e62d42");
        self.service.apply(&self.folder("Photos"), &locked)?;
        let link = self.folder("Raccourci");
        symlink(self.folder("Musique"), &link)?;
        let mut star = styled(Some("phosphor:star"), Some("#e01b24"));
        star.color = Some("#ffffff".to_owned());
        self.service.apply(&link, &star)?;
        Ok(())
    }

    fn cleanup(&self) {
        if let Ok(entries) = self.service.store().all() {
            for entry in entries.values() {
                let folder = Path::new(&entry.folder);
                if folder.is_dir() {
                    let _ = write_custom_icon(folder, None);
                }
            }
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn change_draft(main: &MainWindow, change: impl Fn(&Draft) -> Draft) {
    if let Some(draft) = main.editor.draft() {
        main.editor.show(change(&draft));
    }
}

fn show_badge(main: &Rc<MainWindow>) {
    let editor = &main.editor;
    editor.badge_row.set_enable_expansion(true);
    editor.badge_corners.set_active_name(Some("br"));
    editor.badge_palette.choose(Swatch::Color("#e62d42"));
    glib::timeout_add_local_once(
        STEP * 3,
        clone!(
            #[strong]
            main,
            move || {
                let position = main.editor.settings.vadjustment();
                position.set_value(position.upper());
            }
        ),
    );
}

fn show_picker(main: &Rc<MainWindow>, set: &'static str, query: &'static str) {
    main.choose_glyph(Pictogram::Center);
    glib::timeout_add_local_once(
        STEP,
        clone!(
            #[strong]
            main,
            move || {
                if let Some(picker) = main.picker.borrow().upgrade() {
                    picker.show_collection(set);
                    picker.search.set_text(query);
                }
            }
        ),
    );
}

fn show_sets(main: &Rc<MainWindow>, expand: bool) {
    main.open_sets();
    if expand {
        glib::timeout_add_local_once(
            STEP,
            clone!(
                #[strong]
                main,
                move || {
                    if let Some(sets) = main.sets.borrow().upgrade() {
                        sets.open_set("mes-icones");
                    }
                }
            ),
        );
    }
}

fn star(draft: &Draft) -> Draft {
    draft.with_glyph_name("phosphor:star")
}

fn show_choosing(main: &Rc<MainWindow>, demo: &Demo) {
    main.layout.choose_toggle.set_active(true);
    for name in ["Musique", "Photos"] {
        if let Some(check) = main.check_of(&demo.key(name)) {
            check.set_active(true);
        }
    }
    change_draft(main, star);
}

fn show_later(screen: &str, main: &Rc<MainWindow>, demo: &Demo) {
    match screen {
        "picker" => main.choose_glyph(Pictogram::Center),
        "phosphor" => show_picker(main, "phosphor", ""),
        "emoji" | "darkpicker" => show_picker(main, "emoji", "chat"),
        "brands" => show_picker(main, "brands", "git"),
        "setpicker" => show_picker(main, "mine-mes-icones", ""),
        "tint" => main
            .editor
            .folder_tint_palette
            .choose(Swatch::Color("#ed5b00")),
        "custom" => {
            main.editor.folder_tint_palette.choose_custom("#8e2de2");
            main.editor.color_palette.choose_custom("#00a58e");
        }
        "about" => main
            .window
            .application()
            .into_iter()
            .for_each(|application| application.activate_action("about", None)),
        "colorpicker" | "colorpickerdark" => {
            main.editor.color_palette.custom_button.emit_clicked();
        }
        "badge" => show_badge(main),
        "badgeonly" => {
            show_badge(main);
            change_draft(main, Draft::without_glyph);
        }
        "sets" => show_sets(main, false),
        "setedit" => show_sets(main, true),
        "repair" => main.open_repair(),
        "batch" => {
            main.add_folders(&demo.batch());
            change_draft(main, star);
        }
        "narrowpicker" => {
            main.choose_glyph(Pictogram::Center);
            if let Some(picker) = main.picker.borrow().upgrade() {
                picker.split.set_show_content(false);
            }
        }
        "choosing" | "narrowchoosing" => show_choosing(main, demo),
        "confirm" => {
            show_choosing(main, demo);
            main.ask_removal();
        }
        "removed" => main.ask_removal(),
        "folder" => main.layout.bar.menu_button.popup(),
        "styles" => main.editor.styles_button.popup(),
        "letters" => {
            main.editor.write_letters();
            main.editor.text_row.set_text("ÉT");
        }
        "file" => {
            let logo = resources().join(PHOSPHOR).join("flower.svg");
            let logo = logo.to_string_lossy().into_owned();
            change_draft(main, |draft| draft.with_glyph_file(&logo));
        }
        "waiting" => {
            change_draft(main, star);
            main.reload(Some(&demo.key("Photos")));
        }
        "progress" => main.layout.show_progress(2, 4),
        "shortcuts" => {
            let _ = gtk::prelude::WidgetExt::activate_action(&main.window, "win.shortcuts", None);
        }
        "menu" | "menudark" => {
            if let Some(button) = main.layout.visible_menu() {
                button.popup();
            }
        }
        "restored" => main.show_restore_report(&RestoreReport {
            restored: ["Projets", "Musique", "Photos"]
                .map(|name| demo.key(name))
                .into(),
            missing: vec![demo.key("Anciens")],
            kept: vec![demo.key("Archives")],
            styles_added: 2,
            ..RestoreReport::default()
        }),
        "report" => main.show_regeneration(&RegenerationReport {
            updated: vec![demo.key("Projets"), demo.key("Photos")],
            skipped: vec![
                (demo.key("Archives"), Status::IconChanged),
                (demo.key("Musique"), Status::FolderMissing),
            ],
            ..RegenerationReport::default()
        }),
        _ => {}
    }
}

fn force_scheme(screen: &str) {
    adw::StyleManager::default().set_color_scheme(if DARK_SCREENS.contains(&screen) {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::ForceLight
    });
}

fn arrange(screen: &'static str, main: &Rc<MainWindow>, demo: &Rc<Demo>) {
    let (width, height) = match screen {
        "narrow" | "narrowlist" | "narrowpicker" | "narrowchoosing" | "narrowdark" => (380, 720),
        "badge" | "badgeonly" => (1000, 768),
        _ => (1000, 720),
    };
    main.window.set_default_size(width, height);
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    force_scheme(screen);
    match screen {
        "empty" => {}
        "states" | "report" => main.reload(Some(&demo.key("Archives"))),
        "list" => main.reload(Some(&demo.key("Raccourci"))),
        "new" => main.add_folder(&demo.folder("Vidéos")),
        _ => main.reload(Some(&demo.key("Projets"))),
    }
    let shows_folder = !matches!(screen, "narrowlist" | "narrowchoosing");
    main.layout.split.set_show_content(shows_folder);
    if screen == "toast" {
        main.toast("Icon applied to “Projets”. Press F5 in Nautilus to see it.");
    }
    glib::timeout_add_local_once(
        STEP,
        clone!(
            #[strong]
            main,
            #[strong]
            demo,
            move || show_later(screen, &main, &demo)
        ),
    );
}

fn snapshot(widget: &gtk::Widget, out: &Path) -> Outcome<bool> {
    let (width, height) = (widget.width(), widget.height());
    let recorder = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(widget)).snapshot(&recorder, width.into(), height.into());
    let Some(node) = recorder.to_node() else {
        return Ok(false);
    };
    let display = gdk::Display::default().ok_or("no display")?;
    let renderer = gsk::CairoRenderer::new();
    renderer.realize_for_display(&display)?;
    let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let texture = renderer.render_texture(&node, Some(&area));
    renderer.unrealize();
    texture.save_to_png(out)?;
    Ok(true)
}

fn visible_part(screen: &str, app: &App) -> Option<gtk::Widget> {
    let popover = app
        .main_window()
        .filter(|_| screen.starts_with("menu"))
        .and_then(|main| main.layout.visible_menu()?.popover());
    match popover {
        Some(popover) => Some(popover.upcast()),
        None => Some(app.application.active_window()?.upcast()),
    }
}

fn arguments() -> Outcome<(&'static str, PathBuf)> {
    let arguments: Vec<String> = std::env::args().collect();
    let after = |name: &str| {
        let position = arguments.iter().position(|argument| argument == name)?;
        arguments.get(position + 1).cloned()
    };
    let wanted = after("--capture").ok_or("--capture needs a screen")?;
    let screen = SCREENS.into_iter().find(|screen| *screen == wanted);
    let screen = screen.ok_or_else(|| format!("unknown screen, choose in: {SCREENS:?}"))?;
    let out = after("--out").ok_or("--out needs a file")?;
    Ok((screen, PathBuf::from(out)))
}

fn capture() -> Outcome<()> {
    let (screen, out) = arguments()?;
    gtk::init()?;
    let desktop = Rc::new(Desktop::current());
    let demo = Rc::new(Demo::new(&desktop)?);
    let created = demo.create(screen);
    let service = Rc::clone(&demo.service);
    let app = App::with_service(service, desktop, gio::ApplicationFlags::NON_UNIQUE);
    let saved = Rc::new(Cell::new(false));
    app.application.connect_activate(clone!(
        #[strong]
        app,
        #[strong]
        demo,
        #[strong]
        saved,
        move |application| {
            if let Some(main) = app.main_window() {
                if screen == "starterror" {
                    main.window.destroy();
                    let error = CusticonError::store("example of an unexpected error");
                    let window = error_window(application, &error);
                    force_scheme(screen);
                    window.set_default_size(1000, 720);
                    window.present();
                } else {
                    arrange(screen, &main, &demo);
                }
            }
            let settle = if DIALOG_SCREENS.contains(&screen) {
                DIALOG_SETTLE
            } else {
                SETTLE
            };
            let attempts = Cell::new(0);
            glib::timeout_add_local(
                settle,
                clone!(
                    #[strong]
                    app,
                    #[strong]
                    saved,
                    #[strong]
                    out,
                    move || {
                        let part = visible_part(screen, &app);
                        let taken = part.map(|part| snapshot(&part, &out));
                        saved.set(matches!(taken, Some(Ok(true))));
                        attempts.set(attempts.get() + 1);
                        if !saved.get() && attempts.get() < RETRIES {
                            return glib::ControlFlow::Continue;
                        }
                        app.application.quit();
                        glib::ControlFlow::Break
                    }
                ),
            );
        }
    ));
    if created.is_ok() {
        app.application.run_with_args(&["custicon"]);
    }
    demo.cleanup();
    created?;
    if saved.get() {
        Ok(())
    } else {
        Err("the screen could not be captured".into())
    }
}

pub fn run() -> glib::ExitCode {
    match capture() {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(error) => {
            glib::g_critical!("custicon", "{error}");
            glib::ExitCode::FAILURE
        }
    }
}

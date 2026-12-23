mod support;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use custicon::app::{App, error_window};
use custicon::environment::Desktop;
use custicon::error::CusticonError;
use custicon::iconsets::Rank;
use custicon::metadata::{read_custom_icon, write_custom_icon};
use custicon::preferences::ColorScheme;
use custicon::registry::{Backend, Entry};
use custicon::reports::Status;
use custicon::service::{Service, Surroundings};
use custicon::settings::{MAX_SIZE, Settings};
use custicon::store::Store;
use custicon::ui::colorpicker::ColorPicker;
use custicon::ui::draft::{ColorMode, Draft};
use custicon::ui::palette::Swatch;
use custicon::ui::picker::Picker;
use custicon::ui::symbolic::SymbolicSvg;
use custicon::ui::textures::texture_from_bytes;
use custicon::ui::window::layout::Notice;
use custicon::ui::window::{MainWindow, Pictogram};
use gtk::{gdk, gio, glib};
use support::TestResult;

type Failure = Box<dyn std::error::Error>;

const USER_ICON: &str = "file:///home/someone/my-icon.png";
const PLAIN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><path d=\"M0 0h16v16H0z\"/></svg>";
const PATIENCE: Duration = Duration::from_secs(10);
const NEEDS_FOCUS: &str = "every_control_is_reached_with_the_keyboard";
const SCENARIO: &str = "CUSTICON_SCENARIO";

struct Stage {
    root: PathBuf,
    accent: Rc<RefCell<String>>,
    service: Rc<Service>,
    main: Rc<MainWindow>,
}

fn write_theme(root: &Path) -> std::io::Result<()> {
    let theme = root.join("themes/Blue");
    let places = theme.join("scalable/places");
    fs::create_dir_all(&places)?;
    fs::write(
        theme.join("index.theme"),
        "[Icon Theme]\nName=Blue\nDirectories=scalable/places\n\n[scalable/places]\nSize=128\nMinSize=8\nMaxSize=512\nType=Scalable\nContext=Places\n",
    )?;
    for name in [
        "folder",
        "star-symbolic",
        "heart-symbolic",
        "audio-x-generic-symbolic",
    ] {
        fs::write(places.join(format!("{name}.svg")), PLAIN)?;
    }
    Ok(())
}

impl Stage {
    fn new(app: &adw::Application, label: &str, folders: &[&str]) -> Result<Self, Failure> {
        let name = format!("custicon-interface-{label}-{}", std::process::id());
        let root = glib::user_cache_dir().join(name);
        write_theme(&root)?;
        fs::create_dir_all(root.join("folders"))?;
        let accent = Rc::new(RefCell::new("#3584e4".to_owned()));
        let probe = Rc::clone(&accent);
        let around = Surroundings {
            theme_name: Box::new(|| "Blue".to_owned()),
            accent_color: Box::new(move || probe.borrow().clone()),
            search_dirs: Some(vec![root.join("themes")]),
            backend: Backend::Gvfs,
            icon_sets: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/custicon"),
        };
        let service = Rc::new(Service::new(Store::new(root.join("data")), around));
        for name in folders {
            let folder = root.join("folders").join(name);
            fs::create_dir_all(&folder)?;
            service.apply(&folder, &star())?;
        }
        let desktop = Desktop::with_known("GNOME", false, None);
        let main = MainWindow::new(app, Rc::clone(&service), &desktop);
        main.window.present();
        let stage = Self {
            root,
            accent,
            service,
            main,
        };
        stage.settle();
        Ok(stage)
    }

    fn folder(&self, name: &str) -> Result<PathBuf, Failure> {
        let folder = self.root.join("folders").join(name);
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    fn key(&self, name: &str) -> String {
        let folder = self.root.join("folders").join(name);
        folder.to_string_lossy().into_owned()
    }

    fn entry(&self, name: &str) -> Result<Option<Entry>, Failure> {
        Ok(self.service.store().get(&self.key(name))?)
    }

    fn draft(&self) -> Result<Draft, Failure> {
        Ok(self.main.editor.draft().ok_or("no draft")?)
    }

    fn settle(&self) {
        wait(Duration::from_millis(80));
    }

    fn page(&self) -> String {
        let page = self.main.layout.stack.visible_child_name();
        page.map(String::from).unwrap_or_default()
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut index = 0;
        while let Some(row) = self.main.layout.list.row_at_index(index) {
            if row.is_child_visible() {
                let folder = PathBuf::from(row.tooltip_text().unwrap_or_default());
                names.push(
                    folder
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            index += 1;
        }
        names
    }

    fn click(&self, label: &str) -> TestResult {
        let button = until(|| button_named(self.main.window.upcast_ref(), label));
        button.ok_or(format!("no button “{label}”"))?.emit_clicked();
        self.settle();
        Ok(())
    }

    fn act(&self, name: &str, target: Option<&glib::Variant>) -> TestResult {
        gtk::prelude::WidgetExt::activate_action(&self.main.window, name, target)?;
        self.settle();
        Ok(())
    }

    fn notified(&self, text: &str) -> bool {
        let seen = self.sees_text(text);
        self.main.layout.toasts.dismiss_all();
        self.settle();
        seen
    }

    fn alert(&self) -> Result<adw::AlertDialog, Failure> {
        let dialog = until(|| self.main.window.visible_dialog().and_downcast());
        Ok(dialog.ok_or("no dialog")?)
    }

    fn answer(&self, label: &str) -> TestResult {
        let dialog = self.alert()?;
        let button = until(|| button_named(dialog.upcast_ref(), label));
        button.ok_or(format!("no answer “{label}”"))?.emit_clicked();
        let gone = until(|| {
            (self.main.window.visible_dialog().as_ref() != Some(dialog.upcast_ref())).then_some(())
        });
        gone.ok_or("the dialog stays open")?;
        self.settle();
        Ok(())
    }

    fn sees_text(&self, text: &str) -> bool {
        until(|| {
            let widgets = descendants(self.main.window.upcast_ref());
            let mut labels = widgets
                .iter()
                .filter_map(|widget| widget.downcast_ref::<gtk::Label>());
            labels
                .any(|label| label.is_mapped() && label.text().contains(text))
                .then_some(())
        })
        .is_some()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.main.window.destroy();
        wait(Duration::from_millis(20));
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn star() -> Settings {
    Settings::named("star-symbolic")
}

fn wait(time: Duration) {
    let end = Instant::now() + time;
    let context = glib::MainContext::default();
    while Instant::now() < end {
        if !context.iteration(false) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn until<T>(check: impl Fn() -> Option<T>) -> Option<T> {
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        if let Some(found) = check() {
            return Some(found);
        }
        wait(Duration::from_millis(5));
    }
    None
}

fn descendants(root: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        found.extend(descendants(&widget));
        found.push(widget);
    }
    found
}

fn button_named(root: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    let widgets = descendants(root).into_iter();
    widgets
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .find(|button| button.is_mapped() && button.label().is_some_and(|text| text == label))
}

fn a_folder_is_added_applied_removed_and_restored(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "basics", &[])?;
    let folder = stage.folder("Music")?;
    write_custom_icon(&folder, Some(USER_ICON))?;
    assert_eq!(stage.page(), "empty");
    stage.main.open_files(&[gio::File::for_path(&folder)]);
    stage.settle();
    assert_eq!(stage.page(), "main");
    assert_eq!(stage.names(), ["Music"]);
    assert!(!stage.main.layout.bar.apply.is_sensitive());
    assert!(stage.main.layout.bar.cancel.is_visible());
    assert_eq!(stage.main.layout.bar.removal(), None);
    assert!(stage.entry("Music")?.is_none());
    assert!(!stage.main.has_unsaved_changes());

    stage
        .main
        .editor
        .show(stage.draft()?.with_glyph_name("star-symbolic"));
    assert!(stage.main.layout.bar.apply.is_sensitive());
    stage.main.layout.bar.apply.emit_clicked();
    assert!(stage.notified("Icon applied to “Music”. Press F5 in Nautilus"));
    assert!(!stage.main.layout.bar.cancel.is_visible());
    let mark = read_custom_icon(&folder)?.ok_or("no icon")?;
    assert!(stage.service.store().owns_uri(&mark));
    assert!(!stage.main.has_unsaved_changes());

    stage.act("win.remove", None)?;
    assert!(stage.main.window.visible_dialog().is_none());
    assert_eq!(read_custom_icon(&folder)?.as_deref(), Some(USER_ICON));
    assert_eq!(stage.page(), "empty");
    stage.click("Undo")?;
    assert_eq!(read_custom_icon(&folder)?, Some(mark));
    assert_eq!(stage.names(), ["Music"]);

    stage.main.layout.toasts.dismiss_all();
    stage.act("win.remove", None)?;
    stage.main.add_folder(&folder);
    stage.click("Undo")?;
    assert_eq!(stage.names(), ["Music"]);
    let restored = stage.draft()?.glyph_name;
    assert_eq!(restored.as_deref(), Some("star-symbolic"));

    let other = stage.folder("Later")?;
    stage.main.add_folder(&other);
    assert_eq!(stage.names(), ["Later", "Music"]);
    stage.act("win.cancel", None)?;
    assert_eq!(stage.names(), ["Music"]);
    stage.main.add_folder(&folder);
    assert_eq!(stage.names(), ["Music"]);

    let file = stage.root.join("note.txt");
    fs::write(&file, "")?;
    stage.main.open_files(&[gio::File::for_path(&file)]);
    assert!(stage.sees_text("Custicon customizes folders, not files."));
    stage.answer("Close")?;
    let odd = std::ffi::OsStr::from_bytes(b"bad\xff");
    let odd = stage.root.join("folders").join(odd);
    fs::create_dir(&odd)?;
    stage.main.open_files(&[gio::File::for_path(&odd)]);
    assert!(stage.sees_text("not valid UTF-8"));
    stage.answer("Close")
}

fn the_editor_changes_the_draft(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "editor", &["Docs"])?;
    let editor = &stage.main.editor;
    editor.size_slider.adjustment.set_value(80.3);
    editor.x_slider.adjustment.set_value(-12.5);
    editor.y_slider.adjustment.set_value(7.0);
    let draft = stage.draft()?;
    assert_eq!(
        (draft.size, draft.offset_x, draft.offset_y),
        (0.805, -0.125, 0.07)
    );
    assert!(stage.main.has_unsaved_changes());
    assert!(editor.can_reset());
    let folder = stage.folder("Docs")?;
    stage
        .service
        .apply(&folder, &Settings::named("heart-symbolic"))?;
    stage.main.refresh_if_idle();
    assert_eq!(stage.draft()?, draft);

    let entries = descendants(editor.size_slider.row.upcast_ref()).into_iter();
    let entry = entries
        .filter_map(|widget| widget.downcast::<gtk::Entry>().ok())
        .next();
    let entry = entry.ok_or("no entry")?;
    assert_eq!(entry.text(), "80.5");
    for (typed, size) in [("95,5 %", 0.955), ("abc", 0.955), ("9999", MAX_SIZE)] {
        entry.set_text(typed);
        entry.emit_activate();
        assert_eq!(stage.draft()?.size, size, "{typed}");
        assert_ne!(entry.text(), typed);
    }

    stage.act("win.reset", None)?;
    assert!(stage.draft()?.has_default_appearance());
    assert!(!editor.can_reset());

    editor.folder_tint_palette.choose(Swatch::Color("#ed5b00"));
    editor.color_palette.choose(Swatch::Accent);
    let draft = stage.draft()?;
    assert_eq!(draft.folder_tint_mode, ColorMode::Custom);
    assert_eq!(draft.folder_tint, "#ed5b00");
    assert_eq!(draft.color_mode, ColorMode::Accent);
    editor.color_palette.choose_custom("#123456");
    assert_eq!(stage.draft()?.color, "#123456");
    editor.color_palette.choose(Swatch::Base);
    let draft = stage.draft()?;
    assert_eq!(
        (draft.color_mode, draft.color.as_str()),
        (ColorMode::Base, "#123456")
    );

    editor.text_row.set_text("ABCD");
    assert_eq!(editor.text_row.text(), "ABC");
    let draft = stage.draft()?;
    assert_eq!(
        (draft.glyph_text.as_deref(), draft.glyph_name),
        (Some("ABC"), None)
    );
    editor.text_row.set_text("");
    assert!(!stage.main.layout.bar.apply.is_sensitive());

    let mut unfinished = stage.draft()?;
    unfinished.badge_on = true;
    assert_eq!(unfinished.to_settings().badge_color, None);
    editor.badge_row.set_enable_expansion(true);
    assert!(stage.main.layout.bar.apply.is_sensitive());
    editor.badge_corners.set_active_name(Some("tl"));
    editor.badge_palette.choose(Swatch::Color("#9141ac"));
    editor.badge_size_slider.adjustment.set_value(40.0);
    let badge = stage.draft()?.to_settings();
    assert_eq!(badge.badge_glyph.as_deref(), Some("phosphor:check"));
    assert_eq!(badge.badge_color.as_deref(), Some("#9141ac"));
    assert_eq!((badge.badge_corner.as_str(), badge.badge_size), ("tl", 0.4));
    stage.main.layout.bar.apply.emit_clicked();
    let saved = stage.entry("Docs")?.ok_or("no entry")?;
    assert_eq!(Draft::from_entry(&saved), stage.draft()?);
    editor.badge_row.set_enable_expansion(false);
    assert_eq!(stage.draft()?.badge_color, "#9141ac");
    assert_eq!(stage.draft()?.to_settings().badge_glyph, None);

    let broken = stage.root.join("broken.svg");
    fs::write(&broken, "<svg")?;
    let broken = broken.to_string_lossy().into_owned();
    editor.show(stage.draft()?.with_glyph_file(&broken));
    let blocked = until(|| (!stage.main.layout.bar.apply.is_sensitive()).then_some(()));
    blocked.ok_or("a broken file can be applied")?;
    Ok(())
}

fn several_folders_are_handled_together(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "batch", &["One", "Two"])?;
    let editor = &stage.main.editor;
    let three = stage.folder("Three")?;
    let file = stage.root.join("note.txt");
    fs::write(&file, "")?;
    let one = stage.folder("One")?;
    let files = [&one, &three, &one, &file].map(gio::File::for_path);
    stage.main.open_files(&files);
    stage.settle();
    assert!(stage.notified("1 item ignored"));
    assert_eq!(
        stage.main.layout.bar.apply.label().as_deref(),
        Some("Apply to 2 Folders")
    );
    assert_eq!(
        stage.main.layout.bar.removal().as_deref(),
        Some("Remove 1 Icon…")
    );
    assert!(stage.main.has_unsaved_changes());
    assert!(!stage.main.layout.bar.apply.is_sensitive());
    editor.show(stage.draft()?.with_glyph_name("heart-symbolic"));
    stage.main.layout.bar.apply.emit_clicked();
    assert!(stage.notified("Icon applied to 2 folders"));
    for name in ["One", "Three"] {
        let settings = stage.entry(name)?.ok_or("not applied")?.settings;
        assert_eq!(settings["glyph_name"], "heart-symbolic");
    }
    assert_eq!(stage.names(), ["One", "Three", "Two"]);

    let toggle = &stage.main.layout.choose_toggle;
    toggle.set_active(true);
    let check = |name: &str| stage.main.check_of(&stage.key(name)).ok_or("no check");
    assert!(check("One")?.is_active() && !check("Two")?.is_active());
    check("Two")?.set_active(true);
    assert_eq!(
        stage.main.layout.bar.apply.label().as_deref(),
        Some("Apply to 2 Folders")
    );
    check("One")?.set_active(false);
    assert_eq!(
        stage.main.layout.bar.apply.label().as_deref(),
        Some("Apply")
    );
    assert_eq!(stage.draft()?.folder, Path::new(&stage.key("Two")));
    check("Three")?.set_active(true);
    stage.act("win.remove", None)?;
    assert!(stage.sees_text("Remove the Icons of 2 Folders?"));
    stage.answer("Remove")?;
    assert!(!toggle.is_active());
    assert_eq!(stage.names(), ["One"]);
    stage.click("Undo")?;
    assert_eq!(stage.names(), ["One", "Three", "Two"]);

    let four = stage.folder("Four")?;
    stage.main.add_folder(&four);
    toggle.set_active(true);
    assert!(check("Four")?.is_active());
    check("One")?.set_active(true);
    editor.show(stage.draft()?.with_glyph_name("star-symbolic"));
    stage.main.layout.bar.apply.emit_clicked();
    assert_eq!(stage.names(), ["Four", "One", "Three", "Two"]);
    assert!(!stage.main.has_unsaved_changes());
    stage.service.reset(&four)?;
    fs::remove_dir(&four)?;
    stage.main.refresh_if_idle();

    fs::remove_dir(stage.key("Two"))?;
    stage.act("win.reset-all", None)?;
    stage.answer("Remove All")?;
    assert!(stage.sees_text("2 icons removed"));
    assert!(stage.sees_text("1 folder not found and forgotten"));
    stage.answer("Close")?;
    assert_eq!(stage.page(), "empty");
    Ok(())
}

fn problems_are_shown_and_repaired(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "repair", &["Gone", "Kept", "Lost", "Moved"])?;
    let layout = &stage.main.layout;
    assert_eq!(layout.notice.get(), None);
    let lost = stage.entry("Lost")?.ok_or("no entry")?;
    fs::remove_file(stage.service.store().icon_path(&lost.digest))?;
    for name in ["Gone", "Kept", "Moved"] {
        let digest = stage.entry(name)?.ok_or("no entry")?.digest;
        assert_eq!(digest, lost.digest);
    }
    fs::remove_dir(stage.key("Gone"))?;
    write_custom_icon(&stage.folder("Kept")?, Some(USER_ICON))?;
    let new_place = stage.root.join("elsewhere");
    fs::rename(stage.key("Moved"), &new_place)?;
    stage.main.refresh_if_idle();
    assert_eq!(layout.notice.get(), Some(Notice::Problems));
    assert_eq!(layout.banner.title(), "4 folders to check");
    stage.main.reload(Some(&stage.key("Gone")));
    assert!(stage.sees_text("This folder no longer exists."));
    assert!(!stage.main.layout.bar.apply.is_sensitive());
    assert_eq!(
        stage.main.layout.bar.removal().as_deref(),
        Some("Forget This Folder…")
    );

    stage.main.relocate(&stage.key("Moved"), &new_place);
    assert!(stage.notified("“elsewhere” is back in the list"));
    assert_eq!(stage.names(), ["elsewhere", "Gone", "Kept", "Lost"]);

    stage.main.open_repair();
    let dialog = until(|| stage.main.window.visible_dialog()).ok_or("no dialog")?;
    let checks: Vec<gtk::CheckButton> = descendants(dialog.upcast_ref())
        .into_iter()
        .filter_map(|widget| widget.downcast().ok())
        .collect();
    let name_of = |check: &gtk::CheckButton| {
        let row = check.ancestor(adw::ActionRow::static_type());
        let row = row.and_downcast::<adw::ActionRow>();
        row.map(|row| row.title().to_string())
    };
    let (ticked, others): (Vec<_>, Vec<_>) = checks.iter().partition(|check| check.is_active());
    let names =
        |checks: Vec<&gtk::CheckButton>| checks.into_iter().filter_map(name_of).collect::<Vec<_>>();
    assert_eq!(names(ticked), ["elsewhere", "Lost"]);
    assert_eq!(names(others), ["Kept", "Gone"]);
    for check in &checks {
        check.set_active(false);
    }
    let repair = until(|| button_named(dialog.upcast_ref(), "Repair"));
    assert!(repair.is_some_and(|button| !button.is_sensitive()));
    for check in &checks {
        check.set_active(true);
    }
    stage.click(&format!("Repair {} Folders", checks.len()))?;
    assert_eq!(layout.notice.get(), None);
    assert!(!layout.banner.is_revealed());
    assert_eq!(stage.names(), ["elsewhere", "Kept", "Lost"]);
    let mark = read_custom_icon(&stage.folder("Kept")?)?.ok_or("no icon")?;
    assert!(stage.service.store().owns_uri(&mark));

    write_custom_icon(&stage.folder("Kept")?, Some(USER_ICON))?;
    stage.main.reload(Some(&stage.key("Kept")));
    assert!(stage.sees_text("was replaced outside Custicon"));
    stage.act("win.remove", None)?;
    stage.answer("Forget")?;
    let mark = read_custom_icon(&stage.folder("Kept")?)?;
    assert_eq!(mark.as_deref(), Some(USER_ICON));
    Ok(())
}

fn outdated_icons_are_regenerated(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "outdated", &["One", "Two"])?;
    let notice = || stage.main.layout.notice.get();
    assert_eq!(notice(), None);
    let mut settings = star();
    settings.accent = true;
    stage.service.apply(&stage.folder("One")?, &settings)?;
    stage.main.refresh_if_idle();
    assert_eq!(notice(), None);
    let before = stage.entry("One")?.ok_or("no entry")?.color;
    stage.accent.replace("#e62d42".to_owned());
    stage.main.reload(Some(&stage.key("Two")));
    assert_eq!(notice(), Some(Notice::Outdated));
    stage.main.editor.x_slider.adjustment.set_value(5.0);
    let unsaved = stage.draft()?;
    gtk::prelude::WidgetExt::activate_action(&stage.main.window, "win.regenerate", None)?;
    let can_run = || stage.main.window.is_action_enabled("regenerate");
    assert!(!can_run() && stage.main.layout.progress.reveals_child());
    assert!(stage.sees_text("1 icon updated. Press F5"));
    assert!(stage.main.window.visible_dialog().is_none());
    assert!(can_run() && !stage.main.layout.progress.reveals_child());
    assert_eq!(notice(), None);
    assert_eq!(stage.draft()?, unsaved);
    assert_ne!(stage.entry("One")?.ok_or("no entry")?.color, before);
    gtk::prelude::WidgetExt::activate_action(&stage.main.window, "win.regenerate", None)?;
    stage.main.window.close();
    wait(Duration::from_millis(50));
    Ok(())
}

fn status_of(picker: &Picker) -> String {
    let labels = descendants(picker.dialog.upcast_ref()).into_iter();
    let texts = labels.filter_map(|widget| Some(widget.downcast::<gtk::Label>().ok()?.text()));
    let mut found = texts.filter(|text| text.contains("pictogram") && text.contains("found"));
    found.next().map(String::from).unwrap_or_default()
}

fn pictograms_are_searched_and_chosen(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "picker", &["Docs"])?;
    stage.main.choose_glyph(Pictogram::Center);
    let picker = stage.main.picker.borrow().upgrade().ok_or("no picker")?;
    assert_eq!(picker.collection(), "theme");
    assert_eq!(status_of(&picker), "3 pictograms found");
    let search = |text: &str, expected: &str| {
        picker.search.set_text(text);
        until(|| (status_of(&picker) == expected).then_some(()))
            .ok_or(format!("{text}: {}", status_of(&picker)))
    };
    search("musique", "1 pictogram found")?;
    search("nothing-like-this", "No pictogram found")?;
    picker.show_collection("phosphor");
    search("", "1512 pictograms found")?;
    let category = descendants(picker.dialog.upcast_ref()).into_iter();
    let category = category
        .filter_map(|widget| widget.downcast::<gtk::DropDown>().ok())
        .next();
    let category = category.ok_or("no category")?;
    category.set_selected(1);
    let members = stage.service.icon_sets();
    let members = members.get("phosphor").ok_or("no set")?;
    let first = members.categories().first().cloned().ok_or("no category")?;
    let expected = format!(
        "{} pictograms found",
        members.names_in_category(&first).len()
    );
    assert_eq!(status_of(&picker), expected);
    category.set_selected(0);
    assert_eq!(status_of(&picker), "1512 pictograms found");

    picker.pick("phosphor:heart");
    picker.favorite_button.set_active(true);
    assert_eq!(stage.service.picker_memory().favorites, ["phosphor:heart"]);
    picker.show_collection("favorites");
    assert_eq!(status_of(&picker), "1 pictogram found");
    search("coeur", "1 pictogram found")?;
    search("camera", "No pictogram found")?;
    picker.show_collection("phosphor");
    search("", "1512 pictograms found")?;
    picker.pick("phosphor:star");
    assert!(!picker.favorite_button.is_active());
    picker.pick("phosphor:heart");
    assert!(picker.favorite_button.is_active());
    picker.favorite_button.set_active(false);
    assert!(stage.service.picker_memory().favorites.is_empty());
    let shows = |text: &str| {
        let widgets = descendants(picker.dialog.upcast_ref()).into_iter();
        let mut labels = widgets.filter_map(|widget| widget.downcast::<gtk::Label>().ok());
        labels.any(|label| label.text() == text)
    };
    picker.pick("phosphor:heart");
    assert!(shows("heart") && !shows("heart (Phosphor)"));
    picker.pick("emoji:cat");
    let grid = descendants(picker.dialog.upcast_ref()).into_iter();
    let mut grids = grid.filter_map(|widget| widget.downcast::<gtk::GridView>().ok());
    let grid = grids.next().ok_or("no grid")?;
    let phosphor = stage
        .service
        .icon_sets()
        .search("phosphor", "", 9999, Rank::Tag);
    let heart = phosphor.iter().position(|name| name == "phosphor:heart");
    let heart = u32::try_from(heart.ok_or("no heart")?)?;
    let selection = grid.model().ok_or("no model")?;
    assert!(!selection.is_selected(heart));
    selection.select_item(heart, true);
    assert!(shows("heart"));
    picker.pick("emoji:cat");
    grid.emit_by_name::<()>("activate", &[&heart]);
    stage.settle();
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("phosphor:heart"));
    drop((grid, selection));
    assert_eq!(stage.service.picker_memory().recent, ["phosphor:heart"]);
    let weak = Rc::downgrade(&picker);
    drop(picker);
    until(|| weak.upgrade().is_none().then_some(())).ok_or("the picker is never freed")?;

    stage.main.choose_glyph(Pictogram::Badge);
    let picker = stage.main.picker.borrow().upgrade().ok_or("no picker")?;
    picker.pick("emoji:cat");
    picker.choose_button.emit_clicked();
    let draft = stage.draft()?;
    assert_eq!(draft.badge_glyph.as_deref(), Some("emoji:cat"));
    assert!(draft.badge_on && draft.glyph_name.as_deref() == Some("phosphor:heart"));
    Ok(())
}

fn drawing(path: &Path) -> Result<Vec<u8>, Failure> {
    let snapshot = gtk::Snapshot::new();
    SymbolicSvg::new(path, 32).snapshot(&snapshot, 32.0, 32.0);
    let node = snapshot.to_node().ok_or("nothing drawn")?;
    let node = node.downcast::<gtk::gsk::TextureNode>();
    let texture = node.map_err(|_| "not a texture")?.texture();
    Ok(texture.save_to_png_bytes().to_vec())
}

fn personal_sets_are_managed(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "sets", &["Docs"])?;
    let source = stage.root.join("mine");
    fs::create_dir(&source)?;
    fs::write(source.join("red-car.svg"), PLAIN)?;
    fs::write(
        source.join("blue-boat.svg"),
        PLAIN.replace("16v16H0", "9v9H0"),
    )?;
    fs::write(source.join("broken.svg"), "<svg")?;
    stage.main.open_sets();
    let sets = stage.main.sets.borrow().upgrade().ok_or("no dialog")?;
    assert!(stage.sees_text("No custom set yet"));
    sets.import(source.clone(), "Mine".to_owned());
    sets.import(source.clone(), "Refused while busy".to_owned());
    assert!(stage.sees_text("“Mine” Is Ready"));
    assert!(stage.sees_text("2 icons added, 1 ignored"));
    stage.answer("Close")?;
    assert_eq!(stage.service.custom_sets().len(), 1);
    sets.open_set("mine");
    assert!(stage.sees_text("red-car") && stage.sees_text("blue-boat"));
    let red_car = stage.service.store().sets_dir().join("mine/red-car.svg");
    let before = drawing(&red_car)?;
    fs::copy(source.join("blue-boat.svg"), source.join("red-car.svg"))?;
    sets.import(source, "Mine".to_owned());
    until(|| (drawing(&red_car).ok()? != before).then_some(())).ok_or("old drawing")?;
    stage.answer("Close")?;
    stage
        .main
        .editor
        .show(stage.draft()?.with_glyph_name("mine-mine:red-car"));
    stage.main.layout.bar.apply.emit_clicked();
    let widgets = descendants(sets.dialog.upcast_ref());
    let mut buttons = widgets.iter().filter_map(|widget| widget.downcast_ref());
    let remove = buttons
        .find(|button: &&gtk::Button| button.icon_name().as_deref() == Some("user-trash-symbolic"));
    remove.ok_or("no remove button")?.emit_clicked();
    stage.answer("Remove")?;
    assert_eq!(stage.service.set_icons("mine")?, ["red-car"]);
    let remove_set = || -> TestResult {
        let widgets = descendants(sets.dialog.upcast_ref());
        let mut rows = widgets
            .iter()
            .filter_map(|widget| widget.downcast_ref::<adw::ButtonRow>());
        let row = rows.find(|row| row.title() == "Remove Set");
        row.ok_or("no row")?.emit_by_name::<()>("activated", &[]);
        Ok(())
    };
    remove_set()?;
    stage.answer("Cancel")?;
    assert_eq!(stage.service.custom_sets().len(), 1);
    remove_set()?;
    stage.answer("Remove")?;
    assert!(stage.service.custom_sets().is_empty());
    let entry = stage.entry("Docs")?.ok_or("no entry")?;
    assert_eq!(stage.service.status(&entry), Status::Ok);
    sets.import(stage.root.join("absent"), "None".to_owned());
    assert!(stage.sees_text("Could Not Add the Set"));
    stage.answer("Close")
}

fn styles_and_backups_are_kept(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "styles", &["Docs"])?;
    let editor = &stage.main.editor;
    stage.act("win.export-styles", None)?;
    assert!(stage.sees_text("There are no styles to export."));
    editor.styles_button.popup();
    until(|| editor.no_styles.is_mapped().then_some(())).ok_or("the empty list says nothing")?;
    editor.styles_button.popdown();
    editor.folder_tint_palette.choose(Swatch::Color("#9141ac"));
    let mut appearance = stage.draft()?.appearance();
    stage.service.save_style("Purple", &appearance)?;
    let exported = stage.root.join("styles.json");
    stage.main.export_styles_to(&exported);
    assert!(stage.notified("1 style exported."));
    stage
        .main
        .export_styles_to(&stage.root.join("absent/styles.json"));
    assert!(stage.sees_text("Could Not Export the Styles"));
    stage.answer("Close")?;
    appearance.insert("size".to_owned(), 0.8.into());
    stage.service.save_style("Small", &appearance)?;
    let backup = stage.root.join("backup.json");
    stage.main.backup_to(&backup);
    assert!(stage.sees_text("The file “backup.json” was saved."));
    assert!(stage.sees_text("1 customized folder") && stage.sees_text("2 named styles"));
    stage.answer("Close")?;
    stage.main.backup_to(&stage.root.join("absent/backup.json"));
    assert!(stage.sees_text("Could Not Save the Settings"));
    stage.answer("Close")?;
    stage.main.reload(Some(&stage.key("Docs")));
    assert_eq!(stage.draft()?.size, 1.0);
    let styles = &editor.styles_button;
    styles.popup();
    assert!(!editor.no_styles.is_visible());
    stage.click("Small")?;
    let draft = stage.draft()?;
    assert_eq!((draft.size, draft.folder_tint.as_str()), (0.8, "#9141ac"));
    assert_eq!(draft.glyph_name.as_deref(), Some("star-symbolic"));

    styles.popup();
    let small = until(|| button_named(stage.main.window.upcast_ref(), "Small"));
    let delete = small.and_then(|button| button.next_sibling());
    let delete = delete
        .and_downcast::<gtk::Button>()
        .ok_or("no delete button")?;
    delete.emit_clicked();
    assert!(stage.notified("Style “Small” deleted."));
    assert_eq!(stage.service.styles().len(), 1);
    stage.service.delete_style("Purple")?;
    stage.main.import_styles_from(&exported);
    assert!(stage.notified("1 style imported."));
    assert_eq!(
        stage
            .service
            .styles()
            .first()
            .map(|style| style.name.clone())
            .as_deref(),
        Some("Purple")
    );
    stage
        .main
        .import_styles_from(&stage.root.join("absent.json"));
    assert!(stage.sees_text("Could Not Import the Styles"));
    stage.answer("Close")?;
    let mixed = fs::read_to_string(&exported)?.replace("Purple", "New");
    let mixed = mixed.replacen("\"styles\": [", "\"styles\": [{\"name\": \"\"}, ", 1);
    fs::write(&exported, mixed)?;
    stage.main.import_styles_from(&exported);
    assert!(stage.notified("1 imported, 1 ignored because they are not valid"));

    stage.act("win.cancel", None)?;
    stage.service.reset_all()?;
    stage.main.reload(None);
    assert_eq!(stage.page(), "empty");
    stage.main.confirm_restore(backup.clone());
    assert!(stage.sees_text("The icon of 1 folder will be regenerated"));
    stage.answer("Restore")?;
    assert!(stage.sees_text("1 icon restored") && stage.sees_text("1 style added"));
    stage.answer("Close")?;
    assert_eq!(stage.names(), ["Docs"]);
    fs::write(&backup, "[]")?;
    stage.main.confirm_restore(backup);
    assert!(stage.sees_text("Could Not Restore the Settings"));
    stage.answer("Close")
}

fn the_window_remembers_and_searches(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "window", &["Été", "Photos", "travail"])?;
    let layout = &stage.main.layout;
    assert_eq!(stage.names(), ["Photos", "travail", "Été"]);
    stage.act("win.search", None)?;
    assert!(layout.search_bar.is_search_mode());
    layout.search_entry.set_text("ETE");
    until(|| (stage.names() == ["Été"]).then_some(())).ok_or("the search does not filter")?;
    layout.search_entry.set_text("vail");
    until(|| (stage.names() == ["travail"]).then_some(())).ok_or("the middle is not searched")?;
    layout.search_bar.set_search_mode(false);
    assert_eq!(stage.names().len(), 3);

    let dark = "dark".to_variant();
    stage.act("win.color-scheme", Some(&dark))?;
    assert_eq!(stage.service.color_scheme(), ColorScheme::Dark);
    let style = adw::StyleManager::default();
    assert_eq!(style.color_scheme(), adw::ColorScheme::ForceDark);
    let odd = "purple".to_variant();
    stage.act("win.color-scheme", Some(&odd))?;
    assert_eq!(stage.service.color_scheme(), ColorScheme::Dark);
    let system = "system".to_variant();
    stage.act("win.color-scheme", Some(&system))?;
    assert_eq!(style.color_scheme(), adw::ColorScheme::Default);

    let first = layout.list.row_at_index(0);
    stage.main.refresh_if_idle();
    assert_eq!(layout.list.row_at_index(0), first);
    stage.service.reset(Path::new(&stage.key("travail")))?;
    stage.main.refresh_if_idle();
    assert_eq!(stage.names(), ["Photos", "Été"]);
    assert_eq!(stage.draft()?.folder, Path::new(&stage.key("Photos")));

    fs::write(stage.service.store().registry_path(), "damaged")?;
    let copies = fs::read_dir(stage.root.join("data"))?.flatten();
    for copy in copies.filter(|item| {
        item.file_name()
            .to_string_lossy()
            .contains("registry.json.")
    }) {
        fs::write(copy.path(), "damaged")?;
    }
    stage.main.reload(None);
    assert!(stage.sees_text("Could Not Read the Saved Data"));
    stage.answer("Close")?;
    stage.main.reload(None);
    stage.settle();
    assert!(stage.main.window.visible_dialog().is_none());

    stage.main.window.set_default_size(800, 600);
    stage.main.window.close();
    let state = stage.service.window_state().ok_or("no size")?;
    assert_eq!(
        (state.width, state.height, state.maximized),
        (800, 600, false)
    );
    let weak = Rc::downgrade(&stage.main);
    drop(stage);
    until(|| weak.upgrade().is_none().then_some(())).ok_or("the window is never freed")?;
    Ok(())
}

fn a_custom_color_is_typed(app: &adw::Application) -> TestResult {
    let window = adw::ApplicationWindow::new(app);
    window.present();
    let chosen = Rc::new(RefCell::new(String::new()));
    let known = Rc::clone(&chosen);
    let picker = ColorPicker::new(
        "#808080",
        Box::new(move |color| {
            known.replace(color.to_owned());
        }),
    );
    picker.dialog.present(Some(&window));
    wait(Duration::from_millis(80));
    let entries = descendants(picker.dialog.upcast_ref()).into_iter();
    let entry = entries
        .filter_map(|widget| widget.downcast::<gtk::Entry>().ok())
        .next();
    let entry = entry.ok_or("no entry")?;
    let choose = until(|| button_named(picker.dialog.upcast_ref(), "Choose")).ok_or("no button")?;
    entry.set_text("red");
    choose.emit_clicked();
    assert_eq!(
        (picker.hex().as_str(), chosen.borrow().as_str()),
        ("#808080", "")
    );
    entry.set_text("ABCDEF");
    choose.emit_clicked();
    assert_eq!(chosen.borrow().as_str(), "#abcdef");
    window.destroy();
    Ok(())
}

fn the_application_keeps_one_window(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "application", &[])?;
    let desktop = Rc::new(Desktop::with_known("GNOME", false, None));
    let flags = gio::ApplicationFlags::NON_UNIQUE;
    let opened = App::with_service(Rc::clone(&stage.service), desktop, flags);
    let application = &opened.application;
    assert!(
        application
            .flags()
            .contains(gio::ApplicationFlags::HANDLES_OPEN)
    );
    application.register(gio::Cancellable::NONE)?;
    let first = stage.folder("First")?;
    application.open(&[gio::File::for_path(&first)], "");
    stage.settle();
    let main = opened.main_window().ok_or("no window")?;
    assert_eq!(main.editor.draft().ok_or("no draft")?.folder, first);
    let second = stage.folder("Second")?;
    application.open(&[gio::File::for_path(&second)], "");
    application.activate();
    stage.settle();
    assert_eq!(application.windows().len(), 1);
    assert_eq!(main.editor.draft().ok_or("no draft")?.folder, second);
    for (action, keys) in [("app.quit", "<Control>q"), ("app.help", "F1")] {
        assert_eq!(application.accels_for_action(action), [keys]);
    }
    application.activate_action("quit", None);
    stage.settle();
    assert!(opened.main_window().is_none());

    let error = CusticonError::icon_set("<missing>");
    let window = error_window(application, &error);
    window.present();
    let labels = descendants(window.upcast_ref()).into_iter();
    let mut labels = labels.filter_map(|widget| widget.downcast::<gtk::Label>().ok());
    assert!(labels.any(|label| label.text().contains("<missing>")));
    window.destroy();
    Ok(())
}

fn unapplied_changes_wait(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "waiting", &["One", "Two"])?;
    let main = &stage.main;
    let marked = |name: &str| main.mark_of(&stage.key(name)).is_some_and(|mark| mark);
    let open = |name: &str| main.reload(Some(&stage.key(name)));
    open("One");
    main.editor.size_slider.adjustment.set_value(80.0);
    assert!(marked("One") && !marked("Two"));
    assert!(main.layout.bar.cancel.is_visible());
    main.editor.size_slider.adjustment.set_value(100.0);
    assert!(!marked("One") && !main.layout.bar.cancel.is_visible());
    main.editor.size_slider.adjustment.set_value(80.0);
    open("Two");
    assert_eq!(stage.draft()?.size, 1.0);
    assert!(marked("One") && !main.has_unsaved_changes());
    open("One");
    assert_eq!(stage.draft()?.size, 0.8);
    stage.act("win.cancel", None)?;
    assert_eq!(stage.draft()?.size, 1.0);
    assert!(!marked("One"));

    let new = [stage.folder("Four")?, stage.folder("Five")?];
    main.add_folders(&new);
    stage.settle();
    assert_eq!(stage.names(), ["Five", "Four", "One", "Two"]);
    main.editor
        .show(stage.draft()?.with_glyph_name("heart-symbolic"));
    let row = main.layout.list.row_at_index(2);
    main.layout.list.select_row(row.as_ref());
    assert_eq!(stage.draft()?.folder, Path::new(&stage.key("One")));
    assert!(marked("Four") && marked("Five") && !marked("One"));
    open("Four");
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("heart-symbolic"));
    stage.act("win.cancel", None)?;
    assert_eq!(stage.names(), ["Five", "One", "Two"]);
    open("Five");
    stage.act("win.apply", None)?;
    assert!(stage.entry("Five")?.is_some() && !marked("Five"));

    main.add_folders(&[stage.folder("Six")?, stage.folder("Seven")?]);
    stage.act("win.cancel", None)?;
    assert_eq!(stage.names(), ["Five", "One", "Two"]);

    open("One");
    main.layout.choose_toggle.set_active(true);
    let check = |name: &str| main.check_of(&stage.key(name)).ok_or("no check");
    check("Two")?.set_active(true);
    main.editor.size_slider.adjustment.set_value(60.0);
    check("Five")?.set_active(true);
    assert_eq!(stage.draft()?.size, 0.6);
    for name in ["One", "Two", "Five"] {
        check(name)?.set_active(false);
    }
    assert_eq!(main.layout.bar.apply.label().as_deref(), Some("Apply"));
    main.layout.choose_toggle.set_active(false);

    open("One");
    stage.act("win.remove", None)?;
    assert!(stage.sees_text("Icon removed from “One”"));
    main.toast("Another message");
    assert!(stage.sees_text("Another message"));
    assert!(main.can_undo());
    main.add_folder(&stage.folder("One")?);
    main.editor
        .show(stage.draft()?.with_glyph_name("heart-symbolic"));
    stage.act("win.apply", None)?;
    assert!(!main.can_undo(), "a stale removal can be undone");
    Ok(())
}

fn closing_asks_only_for_waiting_changes(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "closing", &["One", "Two"])?;
    let main = &stage.main;
    let is_open = || app.windows().contains(main.window.upcast_ref());
    main.add_folder(&stage.folder("Three")?);
    assert_eq!(main.waiting_changes(), 0);
    main.editor
        .show(stage.draft()?.with_glyph_name("heart-symbolic"));
    assert_eq!(main.waiting_changes(), 1);
    main.reload(Some(&stage.key("One")));
    main.editor.size_slider.adjustment.set_value(80.0);
    assert_eq!(main.waiting_changes(), 2);
    main.window.close();
    assert!(stage.sees_text("2 folders have changes that are not applied"));
    stage.answer("Cancel")?;
    assert!(main.window.visible_dialog().is_none());
    assert!(is_open());
    assert_eq!(stage.draft()?.size, 0.8);

    stage.act("win.cancel", None)?;
    main.reload(Some(&stage.key("Three")));
    stage.act("win.cancel", None)?;
    assert_eq!(main.waiting_changes(), 0);
    main.add_folders(&[stage.folder("Four")?, stage.folder("Five")?]);
    assert_eq!(main.waiting_changes(), 0);
    main.editor
        .show(stage.draft()?.with_glyph_name("heart-symbolic"));
    assert_eq!(main.waiting_changes(), 2);
    main.window.close();
    stage.answer("Close Without Applying")?;
    assert!(!is_open());
    assert!(stage.entry("Four")?.is_none());
    Ok(())
}

fn glyph_in(stage: &Stage, name: &str) -> Result<String, Failure> {
    let entry = stage.entry(name)?.ok_or("no entry")?;
    let glyph = entry
        .settings
        .get("glyph_name")
        .and_then(|value| value.as_str());
    Ok(glyph.unwrap_or_default().to_owned())
}

fn choose_heart(stage: &Stage) -> TestResult {
    let draft = stage.draft()?.with_glyph_name("heart-symbolic");
    stage.main.editor.show(draft);
    Ok(())
}

fn checked(stage: &Stage, names: &[&str]) -> Vec<bool> {
    let check = |name: &&str| stage.main.check_of(&stage.key(name));
    let is_active = |check: Option<gtk::CheckButton>| check.is_some_and(|check| check.is_active());
    names.iter().map(|name| is_active(check(name))).collect()
}

fn check(stage: &Stage, name: &str, is_on: bool) -> TestResult {
    let check = stage.main.check_of(&stage.key(name));
    check.ok_or("no check")?.set_active(is_on);
    Ok(())
}

fn change_theme(stage: &Stage) -> TestResult {
    let folder = stage.root.join("themes/Blue/scalable/places/folder.svg");
    fs::write(folder, PLAIN.replace("h16v16", "h15v15"))?;
    Ok(())
}

fn several_folders_survive_other_actions(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "survive", &["A", "B", "C"])?;
    let main = &stage.main;
    main.reload(Some(&stage.key("C")));
    stage.act("win.remove", None)?;
    let both = [stage.folder("N1")?, stage.folder("N2")?];
    main.add_folders(&both);
    choose_heart(&stage)?;
    stage.click("Undo")?;
    assert_eq!(main.waiting_changes(), 2);
    assert!(main.layout.list.selected_row().is_none());
    assert_eq!(main.layout.bar.title.title(), "2 folders");
    change_theme(&stage)?;
    stage.act("win.regenerate", None)?;
    assert!(until(|| (!main.layout.progress.reveals_child()).then_some(())).is_some());
    assert_eq!(main.waiting_changes(), 2);
    let first = main.layout.list.row_at_index(0).ok_or("no row")?;
    first.emit_activate();
    stage.settle();
    assert_eq!(main.layout.bar.title.title(), "A");
    main.reload(Some(&stage.key("N1")));
    assert_eq!(stage.draft()?.folder, stage.folder("N1")?);
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("heart-symbolic"));

    main.add_folders(&both);
    main.reload(None);
    main.add_folder(&both[1]);
    assert_eq!(
        stage.draft()?.glyph_name.as_deref(),
        Some("heart-symbolic"),
        "an untouched batch replaces a choice"
    );

    main.add_folders(&both);
    choose_heart(&stage)?;
    stage.act("win.apply", None)?;
    assert_eq!(main.waiting_changes(), 0);
    main.add_folders(&[stage.folder("N3")?, stage.folder("N4")?]);
    choose_heart(&stage)?;
    fs::remove_dir(stage.key("N3"))?;
    stage.act("win.apply", None)?;
    stage.answer("Close")?;
    assert_eq!(glyph_in(&stage, "N4")?, "heart-symbolic");
    assert_eq!(main.waiting_changes(), 1);
    assert_eq!(main.mark_of(&stage.key("N3")), Some(true));
    Ok(())
}

fn the_checked_folders_stay_checked(app: &adw::Application) -> TestResult {
    let names = ["A", "B", "C"];
    let stage = Stage::new(app, "checked", &names)?;
    let main = &stage.main;
    main.layout.choose_toggle.set_active(true);
    choose_heart(&stage)?;
    stage.act("win.apply", None)?;
    assert_eq!(glyph_in(&stage, "A")?, "heart-symbolic");
    assert_eq!(checked(&stage, &names), [true, false, false]);
    check(&stage, "B", true)?;
    assert_eq!(main.layout.bar.title.title(), "2 folders");
    choose_heart(&stage)?;
    change_theme(&stage)?;
    stage.act("win.regenerate", None)?;
    assert!(until(|| (!main.layout.progress.reveals_child()).then_some(())).is_some());
    assert_eq!(checked(&stage, &names), [true, true, false]);
    check(&stage, "C", true)?;
    assert_eq!(main.waiting_changes(), 3);
    assert!(stage.sees_text("Apply to 3 Folders"));
    assert!(stage.sees_text("3 folders"));
    check(&stage, "C", false)?;
    check(&stage, "A", false)?;
    assert_eq!(main.layout.bar.title.title(), "B");
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("heart-symbolic"));
    assert_eq!(main.waiting_changes(), 1);

    check(&stage, "A", true)?;
    choose_heart(&stage)?;
    main.add_folder(&stage.folder("Z")?);
    assert!(!main.layout.choose_toggle.is_active());
    assert_eq!(main.waiting_changes(), 2);
    assert_eq!(main.mark_of(&stage.key("A")), Some(true));
    Ok(())
}

fn a_removal_is_undone_exactly(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "exactly", &["A", "B", "C"])?;
    let main = &stage.main;
    main.reload(Some(&stage.key("C")));
    main.editor.size_slider.adjustment.set_value(60.0);
    stage.act("win.remove", None)?;
    stage.click("Undo")?;
    assert_eq!(stage.draft()?.size, 0.6);
    assert_eq!(main.mark_of(&stage.key("C")), Some(true));
    assert!(stage.notified("Icon restored on “C”"));
    stage.act("win.cancel", None)?;

    stage.act("win.remove", None)?;
    main.add_folder(&stage.folder("C")?);
    choose_heart(&stage)?;
    stage.click("Undo")?;
    assert_eq!(glyph_in(&stage, "C")?, "star-symbolic");
    assert_eq!(
        stage.draft()?.glyph_name.as_deref(),
        Some("heart-symbolic"),
        "undoing erases a newer choice"
    );
    assert!(stage.notified("Icon restored on “C”"));
    stage.act("win.cancel", None)?;

    stage.act("win.remove", None)?;
    let away = stage.root.join("away");
    fs::rename(stage.key("C"), &away)?;
    stage.click("Undo")?;
    stage.answer("Close")?;
    assert!(main.can_undo(), "a failed undo cannot be tried again");
    fs::rename(&away, stage.key("C"))?;
    stage.click("Undo")?;
    assert_eq!(glyph_in(&stage, "C")?, "star-symbolic");
    assert!(stage.notified("Icon restored on “C”"));

    main.reload(Some(&stage.key("A")));
    main.layout.choose_toggle.set_active(true);
    check(&stage, "B", true)?;
    stage.act("win.remove", None)?;
    stage.answer("Remove")?;
    main.add_folder(&stage.folder("A")?);
    choose_heart(&stage)?;
    stage.act("win.apply", None)?;
    assert!(main.can_undo(), "applying to one folder forgets the others");
    main.layout.toasts.dismiss_all();
    Ok(())
}

fn a_found_folder_shows_its_icon(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "found", &["A", "B", "X"])?;
    let main = &stage.main;
    let new = stage.folder("New")?;
    fs::remove_dir(stage.key("A"))?;
    main.add_folder(&new);
    main.relocate(&stage.key("A"), &new);
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("star-symbolic"));
    assert_eq!(main.mark_of(&stage.key("New")), Some(false));

    main.layout.toasts.dismiss_all();
    main.reload(Some(&stage.key("B")));
    stage.act("win.remove", None)?;
    assert!(main.can_undo());
    fs::remove_dir(stage.key("X"))?;
    main.relocate(&stage.key("X"), &stage.folder("B")?);
    assert!(!main.can_undo(), "undoing would replace the found icon");
    Ok(())
}

fn each_action_reaches_its_own_folder(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "reaches", &["A", "B", "C"])?;
    let main = &stage.main;
    main.reload(Some(&stage.key("A")));
    main.choose_glyph(Pictogram::Center);
    stage.settle();
    let picker = main.picker.borrow().upgrade().ok_or("no picker")?;
    main.open_files(&[gio::File::for_path(stage.key("B"))]);
    stage.settle();
    assert!(main.window.visible_dialog().is_none());
    picker.pick("heart-symbolic");
    picker.choose_button.emit_clicked();
    stage.settle();
    assert_eq!(stage.draft()?.glyph_name.as_deref(), Some("star-symbolic"));
    assert_eq!(main.waiting_changes(), 0);

    write_custom_icon(&stage.folder("C")?, Some(USER_ICON))?;
    main.reload(Some(&stage.key("C")));
    choose_heart(&stage)?;
    stage.click("Take Back the Custicon Icon")?;
    assert_eq!(glyph_in(&stage, "C")?, "star-symbolic");
    assert_eq!(main.mark_of(&stage.key("C")), Some(true));

    change_theme(&stage)?;
    gtk::prelude::WidgetExt::activate_action(&main.window, "win.regenerate", None)?;
    gtk::prelude::WidgetExt::activate_action(&main.window, "win.apply", None)?;
    assert!(until(|| (!main.layout.progress.reveals_child()).then_some(())).is_some());
    stage.settle();
    assert!(main.window.visible_dialog().is_none());
    assert_eq!(glyph_in(&stage, "C")?, "heart-symbolic");

    main.add_folder(&stage.folder("N1")?);
    choose_heart(&stage)?;
    stage.act("win.reset-all", None)?;
    stage.answer("Remove All")?;
    stage.answer("Close")?;
    assert_eq!(stage.names(), ["N1"]);
    assert_eq!(main.waiting_changes(), 1);
    stage.act("win.reset-all", None)?;
    assert!(main.window.visible_dialog().is_none());
    Ok(())
}

fn the_narrow_window_keeps_everything(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "narrow", &["One", "Two"])?;
    let layout = &stage.main.layout;
    stage.main.window.set_default_size(380, 640);
    until(|| layout.split.is_collapsed().then_some(())).ok_or("the window stays wide")?;
    assert!(!layout.bar.apply.is_visible());
    layout.choose_toggle.set_active(true);
    layout.split.set_show_content(false);
    for name in ["One", "Two"] {
        let check = stage.main.check_of(&stage.key(name)).ok_or("no check")?;
        check.set_active(true);
        assert!(!layout.split.shows_content());
    }
    stage.settle();
    stage.click("Set Up 2 Folders")?;
    assert!(layout.split.shows_content());
    assert!(button_named(stage.main.window.upcast_ref(), "Apply to 2 Folders").is_some());
    layout.choose_toggle.set_active(false);

    stage.main.choose_glyph(Pictogram::Center);
    let picker = stage.main.picker.borrow().upgrade().ok_or("no picker")?;
    until(|| picker.split.is_collapsed().then_some(())).ok_or("the picker stays wide")?;
    assert!(picker.split.shows_content());
    picker.dialog.force_close();
    stage.settle();

    stage.main.reload(Some(&stage.key("One")));
    layout.split.set_show_content(true);
    stage.act("win.remove", None)?;
    assert!(
        !layout.split.shows_content(),
        "removing an icon shows another folder"
    );
    Ok(())
}

fn is_control(widget: &gtk::Widget) -> bool {
    widget.is_mapped()
        && widget
            .ancestor(gtk::WindowControls::static_type())
            .is_none()
        && widget.ancestor(adw::ToggleGroup::static_type()).is_none()
        && widget.is_sensitive()
        && widget.is_focusable()
        && (widget.is::<gtk::Button>()
            || widget.is::<gtk::ToggleButton>()
            || widget.is::<gtk::CheckButton>()
            || widget.is::<gtk::Switch>()
            || widget.is::<gtk::Text>()
            || widget.is::<gtk::Scale>()
            || widget.is::<gtk::DrawingArea>())
}

fn unreachable(window: &gtk::Window, inside: &gtk::Widget) -> Vec<String> {
    let is_placed = |widget: &gtk::Widget| !is_control(widget) || widget.width() > 10;
    until(|| descendants(inside).iter().all(is_placed).then_some(()));
    let mut reached: Vec<gtk::Widget> = Vec::new();
    for _ in 0..150 {
        inside.child_focus(gtk::DirectionType::TabForward);
        if let Some(focus) = gtk::prelude::GtkWindowExt::focus(window) {
            reached.push(focus);
        }
    }
    descendants(inside)
        .into_iter()
        .filter(|widget| is_control(widget) && !reached.contains(widget))
        .map(|widget| format!("{widget:?} {:?}", widget.css_classes()))
        .collect()
}

fn every_control_is_reached_with_the_keyboard(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "keyboard", &["One", "Two"])?;
    let main = &stage.main;
    until(|| main.window.is_active().then_some(())).ok_or("the window has no focus")?;
    main.reload(Some(&stage.key("One")));
    choose_heart(&stage)?;
    main.editor.badge_row.set_enable_expansion(true);
    stage.settle();
    let missing = unreachable(main.window.upcast_ref(), main.window.upcast_ref());
    assert!(missing.is_empty(), "{missing:#?}");
    assert_eq!(main.layout.bar.title.title(), "One", "Tab opens a folder");
    main.window.set_default_size(380, 640);
    until(|| main.layout.split.is_collapsed().then_some(())).ok_or("the window stays wide")?;
    main.layout.split.set_show_content(true);
    stage.settle();
    let missing = unreachable(main.window.upcast_ref(), main.window.upcast_ref());
    assert!(missing.is_empty(), "narrow: {missing:#?}");
    main.choose_glyph(Pictogram::Center);
    stage.settle();
    let picker = main.picker.borrow().upgrade().ok_or("no picker")?;
    picker.pick("heart-symbolic");
    stage.settle();
    let label = gtk::AccessibleProperty::Label;
    for named in [
        picker.search.upcast_ref::<gtk::Widget>(),
        main.layout.search_entry.upcast_ref(),
        main.layout.list.upcast_ref(),
    ] {
        assert!(gtk::test_accessible_has_property(named, label), "{named:?}");
    }
    let missing = unreachable(main.window.upcast_ref(), picker.dialog.upcast_ref());
    assert!(missing.is_empty(), "{missing:#?}");
    Ok(())
}

fn nothing_is_cut_at_the_smallest_sizes(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "smallest", &["One", "Two"])?;
    let (main, layout) = (&stage.main, &stage.main.layout);
    let needed = || layout.toasts.measure(gtk::Orientation::Horizontal, -1).0;
    main.reload(Some(&stage.key("One")));
    choose_heart(&stage)?;
    main.editor.badge_row.set_enable_expansion(true);
    until(|| (main.editor.preview_size() == 200).then_some(()))
        .ok_or("the default window has one column")?;
    for width in [725, 645] {
        main.window.set_default_size(width, 640);
        until(|| (main.window.width() == width).then_some(())).ok_or("no resize")?;
        stage.settle();
        assert_eq!(layout.split.is_collapsed(), width < 700);
        assert!(needed() <= width, "{width} is too small for {}", needed());
    }

    main.window.set_default_size(360, 640);
    until(|| layout.split.is_collapsed().then_some(())).ok_or("the window stays wide")?;
    layout.show_progress(100, 1000);
    stage.settle();
    assert!(needed() <= 360, "one pane needs {}", needed());
    Ok(())
}

type Scenario = (&'static str, fn(&adw::Application) -> TestResult);

fn gestures(
    stage: &Stage,
) -> Result<(gtk::Picture, gtk::GestureDrag, gtk::EventControllerScroll), Failure> {
    let widgets = descendants(stage.main.window.upcast_ref()).into_iter();
    let pictures = widgets.filter_map(|widget| widget.downcast::<gtk::Picture>().ok());
    for picture in pictures {
        let controllers = picture.observe_controllers();
        let controllers: Vec<_> = controllers.iter::<glib::Object>().flatten().collect();
        let drag = controllers.iter().find_map(|found| found.downcast_ref());
        let wheel = controllers.iter().find_map(|found| found.downcast_ref());
        if let (Some(drag), Some(wheel)) = (drag, wheel) {
            return Ok((
                picture.clone(),
                gtk::GestureDrag::clone(drag),
                gtk::EventControllerScroll::clone(wheel),
            ));
        }
    }
    Err("no picture to drag on".into())
}

fn shows_the_draft(stage: &Stage, picture: &gtk::Picture) -> TestResult {
    let pixels = |texture: &gdk::Texture| {
        let stride = usize::try_from(texture.width()).unwrap_or(0) * 4;
        let mut data = vec![0; stride * usize::try_from(texture.height()).unwrap_or(0)];
        texture.download(&mut data, stride);
        data
    };
    let icon = stage.service.build(&stage.draft()?.to_settings(), None)?;
    let side = stage.main.editor.preview_size() * stage.main.window.scale_factor();
    let expected = pixels(&texture_from_bytes(icon.svg.as_bytes(), side.try_into()?)?);
    let shown = until(|| {
        let texture = picture.paintable().and_downcast::<gdk::Texture>()?;
        (pixels(&texture) == expected).then_some(())
    });
    Ok(shown.ok_or("the preview does not show the last settings")?)
}

fn the_preview_follows_every_gesture(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "gestures", &["First", "Second"])?;
    let (picture, drag, wheel) = gestures(&stage)?;
    let white = Settings {
        color: Some("#ffffff".to_owned()),
        size: 0.4,
        ..star()
    };
    for name in ["First", "Second"] {
        stage.service.apply(&stage.folder(name)?, &white)?;
    }
    stage.main.refresh_if_idle();
    shows_the_draft(&stage, &picture)?;
    let drawn = Rc::new(Cell::new(0));
    let count = Rc::clone(&drawn);
    picture.connect_paintable_notify(move |_| count.set(count.get() + 1));
    let move_by = |distance: f64| drag.emit_by_name::<()>("drag-update", &[&distance, &-distance]);
    let slide = |value: f64| stage.main.editor.x_slider.adjustment.set_value(value);
    let turn = |step: f64| {
        let direction = if step % 2.0 == 0.0 { 1.0 } else { -1.0 };
        wheel.emit_by_name::<bool>("scroll", &[&0.0, &direction]);
    };
    drag.emit_by_name::<()>("drag-begin", &[&100.0, &100.0]);
    let actions: [(&str, &dyn Fn(f64)); 3] =
        [("drag", &move_by), ("slider", &slide), ("wheel", &turn)];
    for (name, action) in actions {
        drawn.set(0);
        let step = Cell::new(0.0);
        let followed = until(|| {
            step.set((step.get() + 1.0) % 20.0);
            action(step.get());
            (drawn.get() >= 2).then_some(())
        });
        followed.ok_or(format!("{name}: the preview waits for the end"))?;
        shows_the_draft(&stage, &picture)?;
    }

    wait(Duration::from_millis(50));
    drawn.set(0);
    for step in 0..20 {
        move_by(f64::from(step));
    }
    assert_eq!(drawn.get(), 0);
    shows_the_draft(&stage, &picture)?;
    wait(Duration::from_millis(50));
    assert_eq!(drawn.get(), 1);

    move_by(30.0);
    drag.emit_by_name::<()>("drag-end", &[&30.0, &-30.0]);
    assert_eq!(
        (stage.draft()?.offset_x, stage.draft()?.offset_y),
        (0.15, -0.15)
    );
    let row = stage.main.layout.list.row_at_index(1);
    stage.main.layout.list.select_row(row.as_ref());
    assert_eq!(stage.draft()?.offset_x, 0.0);
    shows_the_draft(&stage, &picture)?;
    drawn.set(0);
    drag.emit_by_name::<()>("drag-begin", &[&100.0, &100.0]);
    move_by(10.0);
    stage.main.window.destroy();
    wait(Duration::from_millis(1200));
    assert_eq!(drawn.get(), 0);
    Ok(())
}

fn pictogram_center(picture: &gtk::Picture) -> Option<(f64, f64)> {
    let texture = picture.paintable().and_downcast::<gdk::Texture>()?;
    let width = usize::try_from(texture.width()).ok()?;
    let mut data = vec![0; width * 4 * usize::try_from(texture.height()).ok()?];
    texture.download(&mut data, width * 4);
    let (mut across, mut down, mut weight) = (0.0, 0.0, 0.0);
    for (index, pixel) in data.chunks(4).enumerate() {
        let light = f64::from(*pixel.first()?);
        across += light * (index % width) as f64;
        down += light * (index / width) as f64;
        weight += light;
    }
    let zoom = f64::from(picture.width().min(picture.height())) / width as f64;
    (weight > 0.0).then(|| (across / weight * zoom, down / weight * zoom))
}

fn write_hand(folder: &Path) -> std::io::Result<()> {
    let cursors = folder.join("Adwaita/cursors");
    fs::create_dir_all(&cursors)?;
    let header = [
        16,
        0x10000,
        1,
        0xfffd_0002,
        24,
        28,
        36,
        0xfffd_0002,
        24,
        1,
        8,
        8,
        4,
        4,
        0,
    ];
    let numbers = header.iter().flat_map(|number: &u32| number.to_le_bytes());
    let pixels = [255_u8; 8 * 8 * 4];
    let data: Vec<u8> = b"Xcur"
        .iter()
        .copied()
        .chain(numbers)
        .chain(pixels)
        .collect();
    fs::write(cursors.join("grabbing"), data)
}

fn the_hand_holds_the_pictogram(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "pointer", &["First", "Second"])?;
    let (picture, drag, _) = gestures(&stage)?;
    let editor = &stage.main.editor;
    let hands = stage.root.join("hands");
    write_hand(&hands)?;
    editor.cursor_dirs.replace(vec![hands]);
    let white = Settings {
        color: Some("#ffffff".to_owned()),
        ..star()
    };
    stage.service.apply(&stage.folder("First")?, &white)?;
    let between_steps = Settings {
        offset_x: 0.0123,
        ..star()
    };
    stage
        .service
        .apply(&stage.folder("Second")?, &between_steps)?;
    stage.main.refresh_if_idle();
    let frames = Rc::new(Cell::new(0));
    let count = Rc::clone(&frames);
    picture.add_tick_callback(move |_, _| {
        count.set(count.get() + 1);
        glib::ControlFlow::Continue
    });
    let pointer = || picture.cursor().and_then(|cursor| cursor.name());
    let shows = |name: &str| pointer().as_deref() == Some(name);
    let hand = || editor.hand.position();
    let begin = || drag.emit_by_name::<()>("drag-begin", &[&50.0, &50.0]);
    let move_by = |dx: f64, dy: f64| drag.emit_by_name::<()>("drag-update", &[&dx, &dy]);
    let end = || drag.emit_by_name::<()>("drag-end", &[&0.0, &0.0]);
    let cancel = || drag.emit_by_name::<()>("cancel", &[&None::<gdk::EventSequence>]);

    for (width, side) in [(960, 200), (880, 96)] {
        stage.main.window.set_default_size(width, 720);
        let sized = until(|| (picture.width() == side && picture.height() == side).then_some(()));
        sized.ok_or(format!("the preview is not {side} pixels wide"))?;
        shows_the_draft(&stage, &picture)?;
        let start = pictogram_center(&picture).ok_or("no pictogram")?;
        begin();
        let held = hand().ok_or("no hand under the pointer")?;
        assert!(shows("grabbing"));
        frames.set(0);
        until(|| shows("none").then_some(())).ok_or("two pointers are visible")?;
        assert!(frames.get() >= 2, "no pointer for a moment");
        for (dx, dy) in [(17.3, -9.6), (-16.4, 8.2), (0.0, 0.0)] {
            move_by(dx, dy);
            let (x, y) = (dx.round(), dy.round());
            shows_the_draft(&stage, &picture)?;
            let center = pictogram_center(&picture).ok_or("no pictogram")?;
            let place = hand().ok_or("the hand disappears")?;
            assert_eq!((place.0 - held.0, place.1 - held.1), (x, y), "{side}");
            let gap = (center.0 - start.0 - x, center.1 - start.1 - y);
            assert!(gap.0.abs() < 0.1 && gap.1.abs() < 0.1, "{side}: {gap:?}");
        }
        end();
        assert_eq!((hand(), pointer().as_deref()), (None, Some("grab")));
    }

    let before = hand();
    begin();
    move_by(7.0, 0.0);
    assert_eq!(stage.draft()?.offset_x, 7.0 / 96.0);
    let pressed = hand();
    assert_ne!(pressed, before);
    shows_the_draft(&stage, &picture)?;
    assert_ne!(hand(), pressed);
    end();
    assert_eq!(stage.draft()?.offset_x, 0.075);

    begin();
    until(|| shows("none").then_some(())).ok_or("two pointers are visible")?;
    move_by(-5000.0, 0.0);
    until(|| hand().is_none().then_some(())).ok_or("the hand stays outside")?;
    assert!(shows("grabbing"));
    assert_eq!(stage.draft()?.offset_x, -0.5);
    move_by(2.0, 0.0);
    until(|| shows("none").then_some(())).ok_or("the hand does not come back")?;
    assert!(hand().is_some());
    cancel();
    assert_eq!((hand(), pointer().as_deref()), (None, Some("grab")));

    begin();
    move_by(0.0, 8.0);
    let row = stage.main.layout.list.row_at_index(1);
    stage.main.layout.list.select_row(row.as_ref());
    assert_eq!((hand(), pointer().as_deref()), (None, Some("grab")));
    let second = stage.draft()?;
    move_by(20.0, 20.0);
    assert_eq!(stage.draft()?, second);
    end();
    begin();
    move_by(0.0, 0.0);
    end();
    assert_eq!(stage.draft()?, second);
    assert_eq!(second.offset_x, 0.0123);

    editor.cursor_dirs.replace(Vec::new());
    begin();
    move_by(5.0, 0.0);
    shows_the_draft(&stage, &picture)?;
    wait(Duration::from_millis(3500));
    assert_eq!((hand(), pointer().as_deref()), (None, Some("grabbing")));
    end();

    stage
        .main
        .open_files(&[gio::File::for_path(stage.folder("Empty")?)]);
    let is_empty = || stage.draft().is_ok_and(|draft| !draft.has_glyph());
    until(|| is_empty().then_some(())).ok_or("the folder already has a pictogram")?;
    begin();
    move_by(20.0, 20.0);
    assert_eq!((hand(), pointer().as_deref()), (None, Some("grabbing")));
    end();
    assert!(shows("grab"));
    Ok(())
}

const SCENARIOS: &[Scenario] = &[
    (
        "a_folder_is_added_applied_removed_and_restored",
        a_folder_is_added_applied_removed_and_restored,
    ),
    ("the_editor_changes_the_draft", the_editor_changes_the_draft),
    (
        "several_folders_are_handled_together",
        several_folders_are_handled_together,
    ),
    (
        "problems_are_shown_and_repaired",
        problems_are_shown_and_repaired,
    ),
    (
        "outdated_icons_are_regenerated",
        outdated_icons_are_regenerated,
    ),
    (
        "pictograms_are_searched_and_chosen",
        pictograms_are_searched_and_chosen,
    ),
    ("personal_sets_are_managed", personal_sets_are_managed),
    ("styles_and_backups_are_kept", styles_and_backups_are_kept),
    (
        "the_window_remembers_and_searches",
        the_window_remembers_and_searches,
    ),
    ("a_custom_color_is_typed", a_custom_color_is_typed),
    ("unapplied_changes_wait", unapplied_changes_wait),
    (
        "closing_asks_only_for_waiting_changes",
        closing_asks_only_for_waiting_changes,
    ),
    (
        "several_folders_survive_other_actions",
        several_folders_survive_other_actions,
    ),
    (
        "the_checked_folders_stay_checked",
        the_checked_folders_stay_checked,
    ),
    ("a_removal_is_undone_exactly", a_removal_is_undone_exactly),
    (
        "a_found_folder_shows_its_icon",
        a_found_folder_shows_its_icon,
    ),
    (
        "each_action_reaches_its_own_folder",
        each_action_reaches_its_own_folder,
    ),
    (
        "every_control_is_reached_with_the_keyboard",
        every_control_is_reached_with_the_keyboard,
    ),
    (
        "the_preview_follows_every_gesture",
        the_preview_follows_every_gesture,
    ),
    ("the_hand_holds_the_pictogram", the_hand_holds_the_pictogram),
    (
        "nothing_is_cut_at_the_smallest_sizes",
        nothing_is_cut_at_the_smallest_sizes,
    ),
    (
        "the_narrow_window_keeps_everything",
        the_narrow_window_keeps_everything,
    ),
    (
        "the_application_keeps_one_window",
        the_application_keeps_one_window,
    ),
];

fn play(name: &str) -> TestResult {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    let app = adw::Application::new(None, gio::ApplicationFlags::NON_UNIQUE);
    app.register(gio::Cancellable::NONE)?;
    let mut scenarios = SCENARIOS.iter();
    let (_, scenario) = scenarios
        .find(|(known, _)| *known == name)
        .ok_or("unknown scenario")?;
    scenario(&app)
}

fn start(name: &str) -> std::io::Result<Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(["--exact", "the_interface_behaves", "--nocapture"]);
    command.env(SCENARIO, name).env("LC_ALL", "C.UTF-8");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command.spawn()
}

#[test]
fn the_interface_behaves() -> TestResult {
    let wanted = std::env::var(SCENARIO);
    if wanted.is_err() && std::env::var_os("CUSTICON_REQUIRE_DISPLAY").is_none() {
        return Ok(());
    }
    if let Ok(name) = wanted {
        adw::init()?;
        return play(&name);
    }
    let mut running = VecDeque::new();
    for (name, _) in SCENARIOS {
        if *name != NEEDS_FOCUS {
            running.push_back((*name, start(name)?));
        }
    }
    let mut failures = Vec::new();
    let mut is_alone = false;
    while let Some((name, child)) = running.pop_front() {
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let said = [output.stdout, output.stderr].concat();
            failures.push(format!("{name}:\n{}", String::from_utf8_lossy(&said)));
        }
        if running.is_empty() && !is_alone {
            is_alone = true;
            running.push_back((NEEDS_FOCUS, start(NEEDS_FOCUS)?));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

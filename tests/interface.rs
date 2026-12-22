mod support;

use std::cell::RefCell;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
use custicon::ui::window::{MainWindow, Pictogram};
use gtk::{gio, glib};
use support::TestResult;

type Failure = Box<dyn std::error::Error>;

const USER_ICON: &str = "file:///home/someone/my-icon.png";
const PLAIN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><path d=\"M0 0h16v16H0z\"/></svg>";
const PATIENCE: Duration = Duration::from_secs(10);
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
    assert!(!stage.main.editor.apply_button.is_sensitive());
    assert!(stage.entry("Music")?.is_none());
    assert!(!stage.main.has_unsaved_changes());

    stage
        .main
        .editor
        .show(stage.draft()?.with_glyph_name("star-symbolic"));
    assert!(stage.main.editor.apply_button.is_sensitive());
    stage.main.editor.apply_button.emit_clicked();
    assert!(stage.sees_text("Icon applied to “Music”. Press F5 in Nautilus"));
    stage.click("Got It")?;
    let mark = read_custom_icon(&folder)?.ok_or("no icon")?;
    assert!(stage.service.store().owns_uri(&mark));
    assert!(!stage.main.has_unsaved_changes());

    stage.main.confirm_remove();
    assert!(stage.sees_text("Remove the Icon of “Music”?"));
    stage.answer("Cancel")?;
    assert!(stage.entry("Music")?.is_some());
    stage.main.confirm_remove();
    stage.answer("Remove")?;
    assert_eq!(read_custom_icon(&folder)?.as_deref(), Some(USER_ICON));
    assert_eq!(stage.page(), "empty");
    stage.click("Undo")?;
    assert_eq!(read_custom_icon(&folder)?, Some(mark));
    assert_eq!(stage.names(), ["Music"]);

    stage.main.confirm_remove();
    stage.answer("Remove")?;
    stage.main.add_folder(&folder);
    stage.click("Undo")?;
    assert_eq!(stage.names(), ["Music"]);
    let restored = stage.draft()?.glyph_name;
    assert_eq!(restored.as_deref(), Some("star-symbolic"));

    let other = stage.folder("Later")?;
    stage.main.add_folder(&other);
    assert_eq!(stage.names(), ["Later", "Music"]);
    stage.main.confirm_remove();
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
    assert!(editor.reset_button.is_sensitive());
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

    editor.reset_button.emit_clicked();
    assert!(stage.draft()?.has_default_appearance());
    assert!(!editor.reset_button.is_sensitive());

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
    assert!(!editor.apply_button.is_sensitive());

    let mut unfinished = stage.draft()?;
    unfinished.badge_on = true;
    assert_eq!(unfinished.to_settings().badge_color, None);
    editor.badge_switch.set_active(true);
    assert!(editor.apply_button.is_sensitive());
    let (_, corner) = editor.badge_corners.first().ok_or("no corner")?;
    corner.set_active(true);
    editor.badge_palette.choose(Swatch::Color("#9141ac"));
    editor.badge_size_slider.adjustment.set_value(40.0);
    let badge = stage.draft()?.to_settings();
    assert_eq!(badge.badge_glyph.as_deref(), Some("phosphor:check"));
    assert_eq!(badge.badge_color.as_deref(), Some("#9141ac"));
    assert_eq!((badge.badge_corner.as_str(), badge.badge_size), ("tl", 0.4));
    editor.apply_button.emit_clicked();
    let saved = stage.entry("Docs")?.ok_or("no entry")?;
    assert_eq!(Draft::from_entry(&saved), stage.draft()?);
    editor.badge_switch.set_active(false);
    assert_eq!(stage.draft()?.badge_color, "#9141ac");
    assert_eq!(stage.draft()?.to_settings().badge_glyph, None);

    let broken = stage.root.join("broken.svg");
    fs::write(&broken, "<svg")?;
    let broken = broken.to_string_lossy().into_owned();
    editor.show(stage.draft()?.with_glyph_file(&broken));
    let blocked = until(|| (!editor.apply_button.is_sensitive()).then_some(()));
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
        editor.apply_button.label().as_deref(),
        Some("Apply to 2 Folders")
    );
    assert_eq!(
        editor.remove_button.label().as_deref(),
        Some("Remove 1 Icon")
    );
    assert!(stage.main.has_unsaved_changes());
    assert!(!editor.apply_button.is_sensitive());
    editor.show(stage.draft()?.with_glyph_name("heart-symbolic"));
    editor.apply_button.emit_clicked();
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
        editor.apply_button.label().as_deref(),
        Some("Apply to 2 Folders")
    );
    check("One")?.set_active(false);
    assert_eq!(editor.apply_button.label().as_deref(), Some("Apply"));
    assert_eq!(stage.draft()?.folder, Path::new(&stage.key("Two")));
    check("Three")?.set_active(true);
    editor.remove_button.emit_clicked();
    assert!(stage.sees_text("Remove the Icons of 2 Folders?"));
    stage.answer("Remove")?;
    assert!(!toggle.is_active());
    assert_eq!(stage.names(), ["One"]);
    stage.click("Undo")?;
    assert_eq!(stage.names(), ["One", "Three", "Two"]);

    let four = stage.folder("Four")?;
    stage.main.add_folder(&four);
    toggle.set_active(true);
    check("One")?.set_active(true);
    editor.show(stage.draft()?.with_glyph_name("star-symbolic"));
    editor.apply_button.emit_clicked();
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
    assert!(!layout.problems_banner.is_revealed());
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
    assert_eq!(layout.problems_banner.title(), "4 folders to check");
    stage.main.reload(Some(&stage.key("Gone")));
    assert!(stage.sees_text("This folder no longer exists."));
    assert!(!stage.main.editor.apply_button.is_sensitive());
    assert_eq!(
        stage.main.editor.remove_button.label().as_deref(),
        Some("Forget This Folder")
    );

    stage.main.relocate(&stage.key("Moved"), &new_place);
    assert!(stage.notified("“elsewhere” is back in the list"));
    assert_eq!(stage.names(), ["elsewhere", "Gone", "Kept", "Lost"]);

    stage.main.open_repair();
    let dialog = stage.alert()?;
    let checks: Vec<gtk::CheckButton> = descendants(dialog.upcast_ref())
        .into_iter()
        .filter_map(|widget| widget.downcast().ok())
        .collect();
    let name_of = |check: &gtk::CheckButton| {
        let labels = descendants(check.upcast_ref()).into_iter();
        let mut labels = labels.filter_map(|widget| widget.downcast::<gtk::Label>().ok());
        labels.next().map(|label| label.text().to_string())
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
    stage.answer(&format!("Repair {} Folders", checks.len()))?;
    assert!(!layout.problems_banner.is_revealed());
    assert_eq!(stage.names(), ["elsewhere", "Kept", "Lost"]);
    let mark = read_custom_icon(&stage.folder("Kept")?)?.ok_or("no icon")?;
    assert!(stage.service.store().owns_uri(&mark));

    write_custom_icon(&stage.folder("Kept")?, Some(USER_ICON))?;
    stage.main.reload(Some(&stage.key("Kept")));
    assert!(stage.sees_text("was replaced outside Custicon"));
    stage.main.confirm_remove();
    stage.answer("Forget")?;
    let mark = read_custom_icon(&stage.folder("Kept")?)?;
    assert_eq!(mark.as_deref(), Some(USER_ICON));
    Ok(())
}

fn outdated_icons_are_regenerated(app: &adw::Application) -> TestResult {
    let stage = Stage::new(app, "outdated", &["One", "Two"])?;
    let banner = &stage.main.layout.outdated_banner;
    assert!(!banner.is_revealed());
    let mut settings = star();
    settings.accent = true;
    stage.service.apply(&stage.folder("One")?, &settings)?;
    stage.main.refresh_if_idle();
    assert!(!banner.is_revealed());
    let before = stage.entry("One")?.ok_or("no entry")?.color;
    stage.accent.replace("#e62d42".to_owned());
    stage.main.reload(Some(&stage.key("Two")));
    assert!(banner.is_revealed());
    stage.main.editor.x_slider.adjustment.set_value(5.0);
    let unsaved = stage.draft()?;
    gtk::prelude::WidgetExt::activate_action(&stage.main.window, "win.regenerate", None)?;
    assert!(!stage.main.layout.regenerate_button.is_sensitive());
    assert!(stage.sees_text("Regeneration Complete"));
    assert!(stage.sees_text("1 icon updated"));
    stage.answer("Close")?;
    assert!(stage.main.layout.regenerate_button.is_sensitive());
    assert!(!banner.is_revealed());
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
    let set = || picker.set_toggle.active_name().map(String::from);
    assert_eq!(set().as_deref(), Some("theme"));
    assert_eq!(status_of(&picker), "3 pictograms found");
    let search = |text: &str, expected: &str| {
        picker.search.set_text(text);
        until(|| (status_of(&picker) == expected).then_some(()))
            .ok_or(format!("{text}: {}", status_of(&picker)))
    };
    search("musique", "1 pictogram found")?;
    search("nothing-like-this", "No pictogram found")?;
    picker.set_toggle.set_active_name(Some("phosphor"));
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
    sets.expand_all();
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
    stage.main.editor.apply_button.emit_clicked();
    stage.click("Remove")?;
    stage.answer("Remove")?;
    assert_eq!(stage.service.set_icons("mine")?, ["red-car"]);
    stage.click("Remove Set")?;
    stage.answer("Cancel")?;
    assert_eq!(stage.service.custom_sets().len(), 1);
    stage.click("Remove Set")?;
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
    let popover = descendants(editor.root.upcast_ref()).into_iter();
    let menus = popover.filter_map(|widget| widget.downcast::<gtk::MenuButton>().ok());
    let styles = menus.filter(|menu| menu.label().is_some_and(|label| label == "Styles"));
    let styles = styles.last().ok_or("no styles")?;
    styles.popup();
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
    main.window.close();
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

type Scenario = (&'static str, fn(&adw::Application) -> TestResult);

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
    let program = std::env::current_exe()?;
    let mut running = Vec::new();
    for (name, _) in SCENARIOS {
        let mut command = Command::new(&program);
        command.args(["--exact", "the_interface_behaves", "--nocapture"]);
        command.env(SCENARIO, name).env("LC_ALL", "C.UTF-8");
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        running.push((name, command.spawn()?));
    }
    let mut failures = Vec::new();
    for (name, child) in running {
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let said = [output.stdout, output.stderr].concat();
            failures.push(format!("{name}:\n{}", String::from_utf8_lossy(&said)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

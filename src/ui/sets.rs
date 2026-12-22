use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};

use crate::customsets::{
    self, AddReport, ImportReport, MAX_FILES, MAX_SET_NAME, MAX_SETS, SetInfo,
};
use crate::error::{CusticonError, Result};
use crate::i18n::{count_text, fill, gettext, ngettext};
use crate::service::Service;
use crate::textutil::normalize_text;
use crate::ui::dialogs::{Question, alert, alert_error};
use crate::ui::format::folder_name;
use crate::ui::symbolic::{SymbolicSvg, clear_cache};
use crate::ui::widgets::{
    horizontal, keep_until_closed, set_margins, vertical, vertical_scroll, with_classes,
    wrapped_label,
};

const MAX_SHOWN: usize = 100;
const THUMBNAIL: i32 = 28;
const DIALOG_WIDTH: i32 = 720;
const DIALOG_HEIGHT: i32 = 680;

pub struct SetsDialog {
    pub dialog: adw::Dialog,
    window: gtk::Window,
    service: Rc<Service>,
    on_changed: Box<dyn Fn()>,
    list: gtk::ListBox,
    add_button: gtk::Button,
    busy: Cell<bool>,
    opened: RefCell<HashSet<String>>,
    rows: RefCell<HashMap<String, adw::ExpanderRow>>,
    icon_rows: RefCell<HashMap<String, Vec<gtk::Widget>>>,
    searches: RefCell<HashMap<String, String>>,
}

impl fmt::Debug for SetsDialog {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SetsDialog")
            .field("busy", &self.busy)
            .field("opened", &self.opened)
            .finish_non_exhaustive()
    }
}

fn icons_text(count: usize) -> String {
    count_text("%d icon", "%d icons", count)
}

fn named_count(singular: &str, plural: &str, name: &str, count: usize) -> String {
    let number = u32::try_from(count).unwrap_or(u32::MAX);
    fill(
        &ngettext(singular, plural, number),
        &[(name, &count.to_string())],
    )
}

fn added_text(count: usize) -> String {
    named_count(
        "%(added)d icon added",
        "%(added)d icons added",
        "%(added)d",
        count,
    )
}

fn add_report_text(report: &AddReport) -> String {
    let parts = [
        (report.added, added_text(report.added)),
        (
            report.replaced,
            named_count(
                "%(replaced)d replaced",
                "%(replaced)d replaced",
                "%(replaced)d",
                report.replaced,
            ),
        ),
        (
            report.ignored,
            named_count(
                "%(ignored)d ignored",
                "%(ignored)d ignored",
                "%(ignored)d",
                report.ignored,
            ),
        ),
    ];
    let shown = parts.into_iter().filter(|(count, _)| *count > 0);
    let shown: Vec<String> = shown.map(|(_, text)| text).collect();
    let mut text = if shown.is_empty() {
        gettext("Nothing was added.")
    } else {
        format!("{}.", shown.join(", "))
    };
    if report.replaced > 0 {
        text.push_str("\n\n");
        text.push_str(&gettext(
            "The folders that use a replaced icon are marked as outdated: Regenerate updates them.",
        ));
    }
    text
}

fn import_report_text(report: &ImportReport) -> String {
    let mut text = added_text(report.added);
    if report.ignored > 0 {
        text.push_str(&fill(
            &gettext(", %(ignored)d ignored (unreadable, too large or already present)."),
            &[("%(ignored)d", &report.ignored.to_string())],
        ));
    }
    text
}

fn insensitive_row(title: &str) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(title)
        .sensitive(false)
        .build()
}

impl SetsDialog {
    pub fn new(
        window: &impl IsA<gtk::Window>,
        service: Rc<Service>,
        on_changed: Box<dyn Fn()>,
    ) -> Rc<Self> {
        let sets = Rc::new(Self {
            dialog: adw::Dialog::builder()
                .title(gettext("Custom Icon Sets"))
                .content_width(DIALOG_WIDTH)
                .content_height(DIALOG_HEIGHT)
                .build(),
            window: window.clone().upcast(),
            service,
            on_changed,
            list: gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .css_classes(["boxed-list"])
                .build(),
            add_button: with_classes(
                gtk::Button::builder()
                    .label(gettext("Add a Set from a Folder…"))
                    .halign(gtk::Align::Start)
                    .build(),
                &["suggested-action"],
            ),
            busy: Cell::new(false),
            opened: RefCell::default(),
            rows: RefCell::default(),
            icon_rows: RefCell::default(),
            searches: RefCell::default(),
        });
        sets.build();
        sets.add_button.connect_clicked(clone!(
            #[weak]
            sets,
            move |_| sets.pick_folder()
        ));
        sets.refresh();
        keep_until_closed(&sets.dialog, &sets);
        sets
    }

    fn build(&self) {
        let introduction = gettext(
            "Add a folder of SVG files. Custicon keeps a copy, so you can move or delete the original folder afterwards.",
        );
        let limits = fill(
            &gettext(
                "Up to %(sets)d sets and %(files)d SVG files per set. Removing a set does not change the folders already customized: their icons are kept.",
            ),
            &[
                ("%(sets)d", &MAX_SETS.to_string()),
                ("%(files)d", &MAX_FILES.to_string()),
            ],
        );
        let page = vertical(12);
        set_margins(&page, 12, 18, 18);
        page.append(&wrapped_label(&introduction, &["dim-label"]));
        page.append(&self.list);
        page.append(&self.add_button);
        page.append(&wrapped_label(&limits, &["caption", "dim-label"]));
        let clamp = adw::Clamp::builder()
            .maximum_size(DIALOG_WIDTH)
            .child(&page)
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&vertical_scroll(&clamp)));
        self.dialog.set_child(Some(&view));
    }

    pub fn expand_all(&self) {
        let rows: Vec<adw::ExpanderRow> = self.rows.borrow().values().cloned().collect();
        for row in rows {
            row.set_expanded(true);
        }
    }

    fn refresh(self: &Rc<Self>) {
        self.list.remove_all();
        self.rows.borrow_mut().clear();
        self.icon_rows.borrow_mut().clear();
        let sets = self.service.custom_sets();
        if sets.is_empty() {
            self.list
                .append(&insensitive_row(&gettext("No custom set yet")));
        }
        for info in sets {
            self.add_set_row(Rc::new(info));
        }
        self.add_button.set_sensitive(!self.busy.get());
    }

    fn add_set_row(self: &Rc<Self>, info: Rc<SetInfo>) {
        let row = adw::ExpanderRow::builder()
            .title(glib::markup_escape_text(&info.name))
            .subtitle(icons_text(info.count))
            .build();
        let remove = with_classes(
            gtk::Button::builder()
                .label(gettext("Remove Set"))
                .valign(gtk::Align::Center)
                .build(),
            &["destructive-action"],
        );
        remove.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            info,
            move |_| this.confirm_remove(&info)
        ));
        row.add_suffix(&remove);
        row.add_row(&self.set_tools(&info));
        self.rows
            .borrow_mut()
            .insert(info.slug.clone(), row.clone());
        row.connect_expanded_notify(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            info,
            move |row| {
                if row.is_expanded() {
                    this.opened.borrow_mut().insert(info.slug.clone());
                    this.fill_icons(&info);
                } else {
                    this.opened.borrow_mut().remove(&info.slug);
                }
            }
        ));
        self.list.append(&row);
        let is_open = self.opened.borrow().contains(&info.slug);
        if is_open {
            row.set_expanded(true);
        }
    }

    fn set_tools(self: &Rc<Self>, info: &Rc<SetInfo>) -> gtk::Box {
        let add = gtk::Button::with_label(&gettext("Add Icons…"));
        add.add_css_class("suggested-action");
        add.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            info,
            move |_| this.pick_files(&info)
        ));
        let search = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search in this set"))
            .hexpand(true)
            .build();
        if let Some(text) = self.searches.borrow().get(&info.slug) {
            search.set_text(text);
        }
        search.connect_search_changed(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            info,
            move |entry| {
                let text = String::from(entry.text());
                this.searches.borrow_mut().insert(info.slug.clone(), text);
                this.fill_icons(&info);
            }
        ));
        let tools = horizontal(8);
        set_margins(&tools, 8, 8, 12);
        tools.append(&add);
        tools.append(&search);
        tools
    }

    fn fill_icons(self: &Rc<Self>, info: &Rc<SetInfo>) {
        let Some(row) = self.rows.borrow().get(&info.slug).cloned() else {
            return;
        };
        let old = self.icon_rows.borrow_mut().remove(&info.slug);
        for old in old.into_iter().flatten() {
            row.remove(&old);
        }
        let names = match self.service.set_icons(&info.slug) {
            Ok(names) => names,
            Err(error) => {
                alert_error(&self.window, &gettext("Could Not Read the Set"), &error);
                return;
            }
        };
        let search = self.searches.borrow().get(&info.slug).cloned();
        let needle = normalize_text(search.unwrap_or_default().trim());
        let matches = |name: &&String| {
            needle.is_empty()
                || normalize_text(&name.replace('-', " ")).contains(&needle)
                || name.contains(&needle)
        };
        let shown: Vec<&String> = names.iter().filter(matches).collect();
        let mut rows: Vec<gtk::Widget> = Vec::new();
        for name in shown.iter().take(MAX_SHOWN) {
            rows.push(self.icon_row(info, name).upcast());
        }
        if shown.len() > MAX_SHOWN {
            let more = insensitive_row(&gettext("Search to see the other icons"));
            rows.push(more.upcast());
        }
        for icon_row in &rows {
            row.add_row(icon_row);
        }
        self.icon_rows.borrow_mut().insert(info.slug.clone(), rows);
        row.set_subtitle(&icons_text(names.len()));
    }

    fn icon_row(self: &Rc<Self>, info: &Rc<SetInfo>, name: &str) -> adw::ActionRow {
        let item = adw::ActionRow::builder()
            .title(glib::markup_escape_text(name))
            .build();
        let key = info.key();
        let sets = self.service.icon_sets();
        let file = sets
            .get(&key)
            .and_then(|icon_set| icon_set.file(&format!("{key}:{name}")).ok());
        if let Some(file) = file {
            let paintable = SymbolicSvg::new(&file, THUMBNAIL);
            let image = gtk::Image::from_paintable(Some(&paintable));
            image.set_pixel_size(THUMBNAIL);
            item.add_prefix(&image);
        }
        let remove = with_classes(
            gtk::Button::builder()
                .label(gettext("Remove"))
                .valign(gtk::Align::Center)
                .build(),
            &["flat"],
        );
        let name = name.to_owned();
        remove.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            info,
            move |_| this.confirm_remove_icon(&info, &name)
        ));
        item.add_suffix(&remove);
        item
    }

    fn confirm_remove_icon(self: &Rc<Self>, info: &Rc<SetInfo>, name: &str) {
        let body = fill(
            &gettext(
                "“%s” is removed from the set. The folders already customized with it keep their icon.",
            ),
            &[("%s", name)],
        );
        let question = Question {
            heading: &gettext("Remove This Icon?"),
            body: &body,
            accept: &gettext("Remove"),
            is_destructive: true,
        };
        let name = name.to_owned();
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                info,
                move || match this.service.remove_icon(&info.slug, &name) {
                    Ok(()) => {
                        this.fill_icons(&info);
                        (this.on_changed)();
                    }
                    Err(error) => {
                        let heading = gettext("Could Not Remove the Icon");
                        alert_error(&this.window, &heading, &error);
                    }
                }
            ),
        );
    }

    fn confirm_remove(self: &Rc<Self>, info: &Rc<SetInfo>) {
        let body = fill(
            &gettext(
                "“%s” is removed. The folders already customized with its pictograms keep their icons.",
            ),
            &[("%s", &info.name)],
        );
        let question = Question {
            heading: &gettext("Remove This Set?"),
            body: &body,
            accept: &gettext("Remove"),
            is_destructive: true,
        };
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                info,
                move || match this.service.remove_set(&info.slug) {
                    Ok(()) => {
                        this.opened.borrow_mut().remove(&info.slug);
                        this.searches.borrow_mut().remove(&info.slug);
                        this.refresh();
                        (this.on_changed)();
                    }
                    Err(error) => {
                        let heading = gettext("Could Not Remove the Set");
                        alert_error(&this.window, &heading, &error);
                    }
                }
            ),
        );
    }

    fn pick_files(self: &Rc<Self>, info: &Rc<SetInfo>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&gettext("SVG files")));
        filter.add_suffix("svg");
        filter.add_mime_type("image/svg+xml");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Choose SVG Files"))
            .filters(&filters)
            .default_filter(&filter)
            .build();
        chooser.open_multiple(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                info,
                move |result| {
                    let Ok(model) = result else {
                        return;
                    };
                    let files = model.iter::<gio::File>().flatten();
                    let files: Vec<PathBuf> = files.filter_map(|file| file.path()).collect();
                    this.add_files(&info, files);
                }
            ),
        );
    }

    fn pick_folder(self: &Rc<Self>) {
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Choose a Folder of SVG Files"))
            .build();
        chooser.select_folder(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    let Ok(folder) = result else {
                        return;
                    };
                    match folder.path() {
                        Some(path) => this.ask_set_name(path),
                        None => alert(
                            &this.window,
                            &gettext("Folder Not Accessible"),
                            &gettext(
                                "Custicon cannot read this folder. Choose a folder on this computer.",
                            ),
                        ),
                    }
                }
            ),
        );
    }

    fn ask_set_name(self: &Rc<Self>, folder: PathBuf) {
        let name: String = folder_name(&folder).chars().take(MAX_SET_NAME).collect();
        let entry = gtk::Entry::builder()
            .text(name)
            .max_length(i32::try_from(MAX_SET_NAME).unwrap_or(0))
            .activates_default(true)
            .build();
        let question = Question {
            heading: &gettext("Name the Set"),
            body: &gettext(
                "The icons are copied as they are. Make sure you are allowed to use them.",
            ),
            accept: &gettext("Add"),
            is_destructive: false,
        };
        question.ask_text(
            &self.window,
            &entry,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |name| this.import(folder, name)
            ),
        );
    }

    fn add_files(self: &Rc<Self>, info: &Rc<SetInfo>, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let slug = info.slug.clone();
        self.run(
            move |root| customsets::add_icons(root, &slug, &files),
            clone!(
                #[strong]
                info,
                move |this, outcome| match outcome {
                    Ok(report) => {
                        let heading = gettext("Icons Added to “%s”");
                        let heading = fill(&heading, &[("%s", &info.name)]);
                        alert(&this.window, &heading, &add_report_text(&report));
                        this.fill_icons(&info);
                        (this.on_changed)();
                    }
                    Err(error) => {
                        let heading = gettext("Could Not Add the Icons");
                        alert_error(&this.window, &heading, &error);
                    }
                }
            ),
        );
    }

    pub fn import(self: &Rc<Self>, folder: PathBuf, name: String) {
        self.run(
            move |root| customsets::import_set(root, &folder, &name),
            |this, outcome| match outcome {
                Ok(report) => {
                    let heading = fill(&gettext("“%s” Is Ready"), &[("%s", &report.name)]);
                    alert(&this.window, &heading, &import_report_text(&report));
                    (this.on_changed)();
                }
                Err(error) => {
                    alert_error(&this.window, &gettext("Could Not Add the Set"), &error);
                }
            },
        );
    }

    fn run<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
        finished: impl FnOnce(&Rc<Self>, Result<T>) + 'static,
    ) {
        if self.busy.replace(true) {
            return;
        }
        self.add_button.set_sensitive(false);
        self.list.set_sensitive(false);
        self.add_button.set_label(&gettext("Adding…"));
        let root = self.service.store().sets_dir();
        let service = Rc::clone(&self.service);
        let this = Rc::clone(self);
        glib::spawn_future_local(async move {
            let outcome = gio::spawn_blocking(move || work(&root)).await;
            let outcome = outcome.unwrap_or_else(|_| {
                Err(CusticonError::icon_set("the import stopped unexpectedly"))
            });
            service.refresh_sets();
            clear_cache();
            this.busy.set(false);
            this.add_button
                .set_label(&gettext("Add a Set from a Folder…"));
            this.list.set_sensitive(true);
            this.refresh();
            finished(&this, outcome);
        });
    }
}

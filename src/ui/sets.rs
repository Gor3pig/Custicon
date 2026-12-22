use std::cell::{Cell, RefCell};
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
    group, horizontal, keep_until_closed, name_for_readers, set_margins, vertical, vertical_scroll,
    with_classes, wrapped_label,
};

const MAX_SHOWN: usize = 100;
const THUMBNAIL: i32 = 28;
const DIALOG_WIDTH: i32 = 560;
const DIALOG_HEIGHT: i32 = 600;

pub struct SetsDialog {
    pub dialog: adw::Dialog,
    window: gtk::Window,
    service: Rc<Service>,
    on_changed: Box<dyn Fn()>,
    navigation: adw::NavigationView,
    list: adw::PreferencesGroup,
    rows: RefCell<Vec<adw::ActionRow>>,
    add_button: adw::ButtonRow,
    adding: adw::Spinner,
    busy: Cell<bool>,
    page: RefCell<Option<Rc<SetPage>>>,
}

struct SetPage {
    info: SetInfo,
    page: adw::NavigationPage,
    search: gtk::SearchEntry,
    icons: gtk::ListBox,
}

impl fmt::Debug for SetsDialog {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SetsDialog")
            .field("busy", &self.busy)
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
            navigation: adw::NavigationView::new(),
            list: adw::PreferencesGroup::new(),
            rows: RefCell::default(),
            add_button: adw::ButtonRow::builder()
                .start_icon_name("list-add-symbolic")
                .title(gettext("Add a Set from a Folder…"))
                .build(),
            adding: adw::Spinner::builder().visible(false).build(),
            busy: Cell::new(false),
            page: RefCell::default(),
        });
        sets.build();
        sets.add_button.connect_activated(clone!(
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
        let page = vertical(18);
        set_margins(&page, 12, 18, 18);
        page.append(&wrapped_label(&introduction, &[]));
        page.append(&self.list);
        page.append(&group("", &[self.add_button.upcast_ref()]));
        page.append(&wrapped_label(&limits, &["caption", "dim-label"]));
        let clamp = adw::Clamp::builder()
            .maximum_size(DIALOG_WIDTH)
            .child(&page)
            .build();
        let header = adw::HeaderBar::new();
        header.pack_start(&self.adding);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&vertical_scroll(&clamp)));
        let main = adw::NavigationPage::new(&view, &gettext("Custom Icon Sets"));
        self.navigation.add(&main);
        self.dialog.set_child(Some(&self.navigation));
    }

    fn refresh(self: &Rc<Self>) {
        for row in self.rows.take() {
            self.list.remove(&row);
        }
        let sets = self.service.custom_sets();
        let mut rows = Vec::new();
        if sets.is_empty() {
            rows.push(insensitive_row(&gettext("No custom set yet")));
        }
        for info in sets {
            let row = adw::ActionRow::builder()
                .title(&info.name)
                .use_markup(false)
                .subtitle(icons_text(info.count))
                .activatable(true)
                .build();
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            row.connect_activated(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.open_set(&info.slug)
            ));
            rows.push(row);
        }
        for row in &rows {
            self.list.add(row);
        }
        self.rows.replace(rows);
        self.list.set_sensitive(!self.busy.get());
        self.add_button.set_sensitive(!self.busy.get());
    }

    pub fn open_set(self: &Rc<Self>, slug: &str) {
        let mut sets = self.service.custom_sets().into_iter();
        let Some(info) = sets.find(|info| info.slug == slug) else {
            return;
        };
        let search = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search in this set"))
            .hexpand(true)
            .build();
        name_for_readers(&search, &gettext("Search in this set"));
        let add = with_classes(
            gtk::Button::builder().label(gettext("Add Icons…")).build(),
            &["suggested-action"],
        );
        let tools = horizontal(8);
        tools.append(&search);
        tools.append(&add);
        let icons = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let remove = with_classes(
            adw::ButtonRow::builder()
                .title(gettext("Remove Set"))
                .build(),
            &["destructive-action"],
        );
        let content = vertical(18);
        set_margins(&content, 12, 18, 18);
        content.append(&tools);
        content.append(&icons);
        content.append(&group("", &[remove.upcast_ref()]));
        let clamp = adw::Clamp::builder()
            .maximum_size(DIALOG_WIDTH)
            .child(&content)
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&vertical_scroll(&clamp)));
        let page = Rc::new(SetPage {
            page: adw::NavigationPage::new(&view, &info.name),
            info,
            search,
            icons,
        });
        let act = |run: fn(&Rc<Self>, &SetInfo)| {
            let (this, shown) = (Rc::downgrade(self), Rc::downgrade(&page));
            move || {
                if let (Some(this), Some(shown)) = (this.upgrade(), shown.upgrade()) {
                    run(&this, &shown.info);
                }
            }
        };
        let adding = act(Self::pick_files);
        add.connect_clicked(move |_| adding());
        let removing = act(Self::confirm_remove);
        remove.connect_activated(move |_| removing());
        let searching = act(|this, _| this.fill_icons());
        page.search.connect_search_changed(move |_| searching());
        self.navigation.push(&page.page);
        self.page.replace(Some(page));
        self.fill_icons();
    }

    fn fill_icons(self: &Rc<Self>) {
        let Some(shown) = self.page.borrow().clone() else {
            return;
        };
        let names = match self.service.set_icons(&shown.info.slug) {
            Ok(names) => names,
            Err(error) => {
                alert_error(&self.window, &gettext("Could Not Read the Set"), &error);
                return;
            }
        };
        let needle = normalize_text(shown.search.text().trim());
        let matches = |name: &&String| {
            needle.is_empty()
                || normalize_text(&name.replace('-', " ")).contains(&needle)
                || name.contains(&needle)
        };
        let found: Vec<&String> = names.iter().filter(matches).collect();
        shown.icons.remove_all();
        for name in found.iter().take(MAX_SHOWN) {
            shown.icons.append(&self.icon_row(&shown.info, name));
        }
        if found.is_empty() {
            shown
                .icons
                .append(&insensitive_row(&gettext("No pictogram found")));
        }
        if found.len() > MAX_SHOWN {
            shown
                .icons
                .append(&insensitive_row(&gettext("Search to see the other icons")));
        }
    }

    fn icon_row(self: &Rc<Self>, info: &SetInfo, name: &str) -> adw::ActionRow {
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
                .icon_name("user-trash-symbolic")
                .tooltip_text(gettext("Remove"))
                .valign(gtk::Align::Center)
                .build(),
            &["flat"],
        );
        name_for_readers(&remove, &format!("{} {name}", gettext("Remove")));
        let name = name.to_owned();
        let info = info.clone();
        remove.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.confirm_remove_icon(&info, &name)
        ));
        item.add_suffix(&remove);
        item
    }

    fn confirm_remove_icon(self: &Rc<Self>, info: &SetInfo, name: &str) {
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
        let (name, slug) = (name.to_owned(), info.slug.clone());
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || match this.service.remove_icon(&slug, &name) {
                    Ok(()) => {
                        this.fill_icons();
                        this.refresh();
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

    fn confirm_remove(self: &Rc<Self>, info: &SetInfo) {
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
        let slug = info.slug.clone();
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || match this.service.remove_set(&slug) {
                    Ok(()) => {
                        this.navigation.pop();
                        this.page.replace(None);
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

    fn pick_files(self: &Rc<Self>, info: &SetInfo) {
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
        let info = info.clone();
        chooser.open_multiple(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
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

    fn add_files(self: &Rc<Self>, info: &SetInfo, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let (slug, name) = (info.slug.clone(), info.name.clone());
        self.run(
            move |root| customsets::add_icons(root, &slug, &files),
            move |this, outcome| match outcome {
                Ok(report) => {
                    let heading = gettext("Icons Added to “%s”");
                    let heading = fill(&heading, &[("%s", &name)]);
                    alert(&this.window, &heading, &add_report_text(&report));
                    (this.on_changed)();
                }
                Err(error) => {
                    let heading = gettext("Could Not Add the Icons");
                    alert_error(&this.window, &heading, &error);
                }
            },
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

    fn show_busy(&self, busy: bool) {
        self.adding.set_visible(busy);
        self.list.set_sensitive(!busy);
        self.add_button.set_sensitive(!busy);
        self.add_button.set_title(&if busy {
            gettext("Adding…")
        } else {
            gettext("Add a Set from a Folder…")
        });
        if let Some(shown) = self.page.borrow().as_ref() {
            shown.page.set_sensitive(!busy);
        }
    }

    fn run<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce(&Path) -> Result<T> + Send + 'static,
        finished: impl FnOnce(&Rc<Self>, Result<T>) + 'static,
    ) {
        if self.busy.replace(true) {
            return;
        }
        self.show_busy(true);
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
            this.show_busy(false);
            this.refresh();
            this.fill_icons();
            finished(&this, outcome);
        });
    }
}

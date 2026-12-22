mod folderbar;
mod folders;
pub mod layout;
mod library;
mod maintenance;
mod rows;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};

use self::folders::{folders_text, name_of};
use crate::environment::{Desktop, home_access};
use crate::error::Result;
use crate::i18n::{count_text, fill, gettext};
use crate::iconsets::{IconSets, Language};
use crate::preferences::WindowState;
use crate::registry::Entry;
use crate::reports::{RegenerationReport, Snapshot, Status};
use crate::service::Service;
use crate::suggestions::suggest;
use crate::ui::appearance::apply_color_scheme;
use crate::ui::dialogs::{Question, alert, alert_error};
use crate::ui::draft::Draft;
use crate::ui::editor::{Editor, Event, GLYPH_SIZE, Pictograms, SMALL_SIZES, Shown, Suggestion};
use crate::ui::format::folder_name;
use crate::ui::messages::{banner_action, describe_error, status_banner};
use crate::ui::picker::{Picker, Request};
use crate::ui::sets::SetsDialog;
use crate::ui::symbolic::SymbolicSvg;
use crate::ui::textures::{texture_from_bytes, texture_from_file};
use crate::ui::windowstate::{initial_state, screen_size};
use layout::{Alerts, Layout};
use rows::{Row, Signature};

const SUGGESTION_LIMIT: usize = 6;
const PICKER_SUGGESTION_LIMIT: usize = 8;
const SUGGESTION_ICON_SIZE: i32 = 22;
const PREVIEW_DELAY: Duration = Duration::from_millis(50);
const TOAST_SECONDS: u32 = 8;

#[derive(Debug, Clone, PartialEq)]
enum Viewed {
    New,
    Stored(Box<Entry>, Status),
}

struct Regeneration {
    waiting: std::vec::IntoIter<Entry>,
    report: RegenerationReport,
    total: usize,
}

#[derive(Debug, Clone)]
struct Removal {
    snapshot: Snapshot,
    waiting: Option<Draft>,
}

impl Removal {
    fn folder(&self) -> &str {
        &self.snapshot.entry.folder
    }
}

struct Undo {
    toast: adw::Toast,
    removals: Rc<RefCell<Vec<Removal>>>,
}

type Step = fn(&Rc<MainWindow>);

#[derive(Debug, Default)]
struct Suggested {
    sets: Option<Rc<IconSets>>,
    names: HashMap<(String, usize), Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pictogram {
    Center,
    Badge,
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub layout: Layout,
    pub editor: Rc<Editor>,
    pub picker: RefCell<Weak<Picker>>,
    pub sets: RefCell<Weak<SetsDialog>>,
    service: Rc<Service>,
    manager: String,
    drafts: RefCell<HashMap<String, Draft>>,
    alerts: RefCell<Alerts>,
    undo: RefCell<Vec<Undo>>,
    is_closing: Cell<bool>,
    batch: RefCell<Option<Vec<PathBuf>>>,
    choosing: Cell<bool>,
    current: RefCell<Option<String>>,
    viewed: RefCell<Option<Viewed>>,
    reloading: Cell<bool>,
    rows: RefCell<Vec<Row>>,
    rows_shown: RefCell<Option<Signature>>,
    row_textures: RefCell<HashMap<(String, u16), gdk::Texture>>,
    plain_textures: RefCell<HashMap<(PathBuf, u16), gdk::Texture>>,
    suggested: RefCell<Suggested>,
    shown_error: RefCell<Option<String>>,
    preview_source: RefCell<Option<glib::SourceId>>,
    regeneration: RefCell<Option<Regeneration>>,
    regeneration_source: RefCell<Option<glib::SourceId>>,
}

impl fmt::Debug for MainWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MainWindow")
            .field("current", &self.current)
            .field("drafts", &self.drafts)
            .field("batch", &self.batch)
            .field("choosing", &self.choosing)
            .finish_non_exhaustive()
    }
}

fn pictograms(service: &Rc<Service>) -> Pictograms {
    let (names, images) = (Rc::clone(service), Rc::clone(service));
    Pictograms {
        name: Box::new(move |name| names.icon_sets().display_name(name, Language::current())),
        image: Box::new(move |name| {
            let sets = images.icon_sets();
            if let Some(icon_set) = sets.for_name(name) {
                let file = icon_set.file(name).ok()?;
                return Some(SymbolicSvg::new(&file, GLYPH_SIZE).upcast());
            }
            let theme = images.icon_theme(None).ok()?;
            Some(theme.paintable(name, GLYPH_SIZE, 1).ok()?.upcast())
        }),
    }
}

fn as_length(length: i64) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}

fn plain_toast(title: &str) -> adw::Toast {
    adw::Toast::builder()
        .title(title)
        .timeout(TOAST_SECONDS)
        .priority(adw::ToastPriority::High)
        .use_markup(false)
        .build()
}

impl MainWindow {
    pub fn new(
        application: &adw::Application,
        service: Rc<Service>,
        desktop: &Desktop,
    ) -> Rc<Self> {
        let state = initial_state(service.window_state(), screen_size());
        apply_color_scheme(service.color_scheme());
        let manager = desktop
            .file_manager_name()
            .map_or_else(|| gettext("your file manager"), str::to_owned);
        let editor = Editor::new(&manager, pictograms(&service));
        let layout = Layout::new(&editor.root);
        let window = adw::ApplicationWindow::builder()
            .application(application)
            .title(crate::config::APP_NAME)
            .default_width(as_length(state.width))
            .default_height(as_length(state.height))
            .content(&layout.toasts)
            .build();
        let main = Rc::new(Self {
            window,
            layout,
            editor,
            picker: RefCell::default(),
            sets: RefCell::default(),
            service,
            manager,
            drafts: RefCell::default(),
            alerts: RefCell::default(),
            undo: RefCell::default(),
            is_closing: Cell::default(),
            batch: RefCell::default(),
            choosing: Cell::new(false),
            current: RefCell::default(),
            viewed: RefCell::default(),
            reloading: Cell::new(false),
            rows: RefCell::default(),
            rows_shown: RefCell::default(),
            row_textures: RefCell::default(),
            plain_textures: RefCell::default(),
            suggested: RefCell::default(),
            shown_error: RefCell::default(),
            preview_source: RefCell::default(),
            regeneration: RefCell::default(),
            regeneration_source: RefCell::default(),
        });
        main.connect(desktop);
        if state.maximized {
            main.window.maximize();
        }
        main.service.cleanup();
        main.reload(None);
        main
    }

    fn connect(self: &Rc<Self>, desktop: &Desktop) {
        self.add_actions();
        self.connect_layout(desktop);
        self.connect_list();
        self.layout.add_narrow_layout(&self.window);
        self.editor.connect_event(clone!(
            #[weak(rename_to = this)]
            self,
            move |event| this.on_event(event)
        ));
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.connect_drop(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let Ok(files) = value.get::<gdk::FileList>() else {
                    return false;
                };
                this.open_files(&files.files());
                true
            }
        ));
        self.window.add_controller(drop);
        self.window.connect_close_request(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if !this.is_closing.get() && this.waiting_changes() > 0 {
                    this.confirm_close();
                    return glib::Propagation::Stop;
                }
                this.on_close();
                glib::Propagation::Proceed
            }
        ));
        self.window.connect_is_active_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |window| {
                if window.is_active() {
                    this.refresh_if_idle();
                }
            }
        ));
        if let Some(settings) = gtk::Settings::default() {
            settings.connect_gtk_icon_theme_name_notify(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.on_theme_changed()
            ));
        }
        adw::StyleManager::default().connect_accent_color_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.on_theme_changed()
        ));
    }

    fn on_event(self: &Rc<Self>, event: Event) {
        match event {
            Event::Changed(draft) => self.on_draft_changed(*draft),
            Event::ChooseGlyph => self.choose_glyph(Pictogram::Center),
            Event::ChooseBadgeGlyph => self.choose_glyph(Pictogram::Badge),
            Event::BrowseGlyph => self.browse_glyph(),
            Event::PickSuggestion(name) => self.set_glyph(Pictogram::Center, &name),
            Event::BannerAction => self.on_banner_action(),
            Event::PreviewResized => self.schedule_preview(),
            Event::ApplyStyle(name) => self.apply_style(&name),
            Event::DeleteStyle(name) => self.delete_style(&name),
            Event::SaveStyle => self.save_style(),
        }
    }

    fn try_or_alert<T>(&self, heading: &str, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                alert_error(&self.window, heading, &error);
                None
            }
        }
    }

    pub fn toast(&self, title: &str) {
        self.layout.toasts.add_toast(plain_toast(title));
    }

    fn removal_title(&self, folders: &[&str]) -> String {
        if let [folder] = folders {
            return self.folder_text(
                &gettext("Icon removed from “%(folder)s”. Press F5 in %(manager)s to see it."),
                &name_of(folder),
            );
        }
        folders_text(
            "Icon removed from %(count)d folder. Press F5 in %(manager)s to see it.",
            "Icons removed from %(count)d folders. Press F5 in %(manager)s to see it.",
            folders.len(),
            &self.manager,
        )
    }

    fn toast_undo(self: &Rc<Self>, removals: Vec<Removal>) {
        if removals.is_empty() {
            return;
        }
        let folders: Vec<&str> = removals.iter().map(Removal::folder).collect();
        let toast = plain_toast(&self.removal_title(&folders));
        toast.set_timeout(0);
        toast.set_button_label(Some(&gettext("Undo")));
        let removals = Rc::new(RefCell::new(removals));
        toast.connect_button_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            removals,
            move |_| this.undo_removals(removals.take())
        ));
        toast.connect_dismissed(clone!(
            #[weak(rename_to = this)]
            self,
            move |toast| this.undo.borrow_mut().retain(|undo| undo.toast != *toast)
        ));
        self.undo.borrow_mut().push(Undo {
            toast: toast.clone(),
            removals,
        });
        self.layout.toasts.add_toast(toast);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.borrow().is_empty()
    }

    fn forget_undo(&self, folders: &[String]) {
        let mut stale: Vec<adw::Toast> = Vec::new();
        for undo in self.undo.borrow().iter() {
            let mut removals = undo.removals.borrow_mut();
            let before = removals.len();
            removals.retain(|removal| !folders.iter().any(|folder| folder == removal.folder()));
            if removals.is_empty() {
                stale.push(undo.toast.clone());
            } else if removals.len() < before {
                let left: Vec<&str> = removals.iter().map(Removal::folder).collect();
                undo.toast.set_title(&self.removal_title(&left));
            }
        }
        for toast in stale {
            toast.dismiss();
        }
    }

    fn see_in_manager(&self) -> String {
        fill(
            &gettext("Press F5 in %s to see the changes."),
            &[("%s", &self.manager)],
        )
    }

    fn entry(&self, key: &str) -> Option<Entry> {
        match self.service.store().get(key) {
            Ok(entry) => entry,
            Err(error) => {
                self.report_registry_error(&error);
                None
            }
        }
    }

    fn view_of(&self, key: &str) -> Option<Viewed> {
        match self.entry(key) {
            Some(entry) => {
                let status = self.service.status(&entry);
                Some(Viewed::Stored(Box::new(entry), status))
            }
            None => self
                .drafts
                .borrow()
                .contains_key(key)
                .then_some(Viewed::New),
        }
    }

    fn shown_status(&self) -> Option<Status> {
        match self.viewed.borrow().as_ref() {
            Some(Viewed::Stored(_, status)) => Some(*status),
            Some(Viewed::New) | None => None,
        }
    }

    fn show_key(self: &Rc<Self>, key: &str) {
        self.batch.replace(None);
        self.current.replace(Some(key.to_owned()));
        let viewed = self.view_of(key);
        self.viewed.replace(viewed.clone());
        let waiting = self.drafts.borrow().get(key).cloned();
        match viewed {
            Some(Viewed::New) => {
                if let Some(draft) = waiting {
                    self.load(draft, Status::Ok);
                }
            }
            Some(Viewed::Stored(entry, status)) => {
                self.load(waiting.unwrap_or_else(|| Draft::from_entry(&entry)), status);
            }
            None => self.load(Draft::new(key), Status::Ok),
        }
    }

    fn load(self: &Rc<Self>, draft: Draft, status: Status) {
        let name = folder_name(&draft.folder);
        self.layout.content_page.set_title(&name);
        self.editor.load(
            draft,
            &Shown {
                status: Some(status),
                banner: status_banner(status).as_deref(),
                banner_action: banner_action(status).as_deref(),
            },
        );
        self.refresh_styles();
        self.refresh_suggestions(&name);
        self.refresh_bar();
        self.schedule_preview();
    }

    fn suggestions_for(&self, name: &str, limit: usize) -> Vec<String> {
        let sets = self.service.icon_sets();
        let mut suggested = self.suggested.borrow_mut();
        let is_current = suggested
            .sets
            .as_ref()
            .is_some_and(|known| Rc::ptr_eq(known, &sets));
        if !is_current {
            suggested.sets = Some(Rc::clone(&sets));
            suggested.names.clear();
        }
        let found = suggested.names.entry((name.to_owned(), limit));
        found.or_insert_with(|| suggest(name, &sets, limit)).clone()
    }

    fn refresh_suggestions(&self, name: &str) {
        let sets = self.service.icon_sets();
        let language = Language::current();
        let suggestion = |name: String| {
            let icon_set = sets.for_name(&name)?;
            let file = icon_set.file(&name).ok()?;
            Some(Suggestion {
                label: icon_set.label(&name, language),
                paintable: SymbolicSvg::new(&file, SUGGESTION_ICON_SIZE).upcast(),
                name,
            })
        };
        let names = self.suggestions_for(name, SUGGESTION_LIMIT);
        let suggestions: Vec<Suggestion> = names.into_iter().filter_map(suggestion).collect();
        self.editor.set_suggestions(&suggestions);
    }

    fn on_draft_changed(self: &Rc<Self>, draft: Draft) {
        if self.batch.borrow().is_none()
            && let Some(key) = draft.folder.to_str()
        {
            let is_stored = match self.viewed.borrow().as_ref() {
                Some(Viewed::Stored(entry, _)) => {
                    Draft::from_entry(entry).to_settings() == draft.to_settings()
                }
                Some(Viewed::New) | None => false,
            };
            let mut drafts = self.drafts.borrow_mut();
            if is_stored {
                drafts.remove(key);
            } else {
                drafts.insert(key.to_owned(), draft.clone());
            }
        }
        self.refresh_marks();
        self.refresh_bar();
        self.schedule_preview();
    }

    fn cancel_preview(&self) {
        if let Some(waiting) = self.preview_source.take() {
            waiting.remove();
        }
    }

    fn schedule_preview(self: &Rc<Self>) {
        self.cancel_preview();
        let source = glib::timeout_add_local_once(
            PREVIEW_DELAY,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    this.preview_source.take();
                    this.render_preview();
                }
            ),
        );
        self.preview_source.replace(Some(source));
    }

    fn scale(&self) -> u16 {
        u16::try_from(self.window.scale_factor().max(1)).unwrap_or(1)
    }

    fn render_preview(self: &Rc<Self>) {
        let Some(draft) = self.editor.draft() else {
            return;
        };
        let theme = self.service.current_theme();
        match self.preview_textures(&draft, &theme) {
            Ok((big, small)) => {
                let note = fill(
                    &gettext("Live preview with the folder icon of the current theme (%s)."),
                    &[("%s", &theme)],
                );
                self.editor.set_accent_color(&self.service.accent_color());
                self.editor.set_preview(Some(&big), &small, &note);
            }
            Err(error) => {
                let message = describe_error(&error);
                let first = message.lines().next().unwrap_or_default();
                self.editor.set_preview(None, &[], first);
            }
        }
        self.refresh_bar();
    }

    fn preview_textures(
        &self,
        draft: &Draft,
        theme: &str,
    ) -> Result<(gdk::Texture, Vec<gdk::Texture>)> {
        let settings = draft.to_settings();
        let scale = self.scale();
        let pixels = |size: i32| u16::try_from(size).unwrap_or(1).saturating_mul(scale);
        let render_all = |render: &dyn Fn(u16) -> Result<gdk::Texture>| {
            let small: Result<Vec<_>> = SMALL_SIZES
                .into_iter()
                .map(|size| render(pixels(size)))
                .collect();
            Ok((render(pixels(self.editor.preview_size()))?, small?))
        };
        if draft.is_ready() {
            let built = self.service.build(&settings, Some(theme))?;
            self.editor
                .set_computed(Some(&built.color), built.folder_tint.as_deref());
            return render_all(&|size| texture_from_bytes(built.svg.as_bytes(), size));
        }
        if let Some((svg, tint)) = self.service.folder_preview(&settings)? {
            self.editor.set_computed(None, Some(&tint));
            return render_all(&|size| texture_from_bytes(&svg, size));
        }
        let folder = self.service.folder_file(Some(theme))?;
        self.editor.set_computed(None, None);
        render_all(&|size| texture_from_file(&folder, size))
    }

    pub fn choose_glyph(self: &Rc<Self>, target: Pictogram) {
        let Some(draft) = self.editor.draft() else {
            return;
        };
        let theme = match self.service.icon_theme(None) {
            Ok(theme) => theme,
            Err(error) => {
                let heading = gettext("An icon that is needed was not found in your icon theme.");
                alert(&self.window, &heading, &error.to_string());
                return;
            }
        };
        let folder = draft.folder.clone();
        let name = folder_name(&folder);
        let service = Rc::clone(&self.service);
        let picker = Picker::new(Request {
            theme,
            sets: self.service.icon_sets(),
            current: match target {
                Pictogram::Center => draft.glyph_name,
                Pictogram::Badge => draft.badge_glyph,
            },
            memory: self.service.picker_memory(),
            suggestions: self.suggestions_for(&name, PICKER_SUGGESTION_LIMIT),
            folder_name: name,
            on_favorite: Box::new(move |name, favorite| service.set_favorite(name, favorite)),
            on_chosen: Box::new(clone!(
                #[weak(rename_to = this)]
                self,
                move |name: &str| {
                    if this.is_editing(&folder) {
                        this.set_glyph(target, name);
                    }
                }
            )),
        });
        picker.dialog.present(Some(&self.window));
        self.picker.replace(Rc::downgrade(&picker));
    }

    fn is_editing(&self, folder: &Path) -> bool {
        let draft = self.editor.draft();
        draft.is_some_and(|draft| draft.folder == folder)
    }

    pub(super) fn close_dialogs(&self) {
        while let Some(dialog) = self.window.visible_dialog() {
            dialog.force_close();
            if self.window.visible_dialog().as_ref() == Some(&dialog) {
                break;
            }
        }
    }

    fn set_glyph(self: &Rc<Self>, target: Pictogram, name: &str) {
        let Some(mut draft) = self.editor.draft() else {
            return;
        };
        self.service.remember_glyph(name);
        match target {
            Pictogram::Center => draft = draft.with_glyph_name(name),
            Pictogram::Badge => {
                draft.badge_glyph = Some(name.to_owned());
                draft.badge_on = true;
            }
        }
        self.editor.show(draft);
    }

    fn browse_glyph(self: &Rc<Self>) {
        let Some(folder) = self.editor.draft().map(|draft| draft.folder) else {
            return;
        };
        let images = gtk::FileFilter::new();
        images.set_name(Some(&gettext("SVG and PNG images")));
        images.add_mime_type("image/svg+xml");
        images.add_mime_type("image/png");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&images);
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Choose a Pictogram File"))
            .filters(&filters)
            .default_filter(&images)
            .build();
        chooser.open(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    let path = result.ok().and_then(|file| file.path());
                    let draft = this.editor.draft();
                    let draft = draft.filter(|draft| draft.folder == folder);
                    let (Some(path), Some(draft)) = (path, draft) else {
                        return;
                    };
                    match path.to_str() {
                        Some(path) => this.editor.show(draft.with_glyph_file(path)),
                        None => this.alert_bad_name(),
                    }
                }
            ),
        );
    }

    fn alert_bad_name(&self) {
        alert(
            &self.window,
            &gettext("Name Not Supported"),
            &gettext("This name is not valid UTF-8 text, so Custicon cannot use it."),
        );
    }

    pub fn has_unsaved_changes(&self) -> bool {
        let current = self.current.borrow();
        let is_stored = self.shown_status().is_some();
        self.batch.borrow().is_some()
            || current
                .as_ref()
                .is_some_and(|key| is_stored && self.drafts.borrow().contains_key(key))
    }

    pub fn refresh_if_idle(self: &Rc<Self>) {
        if self.rows.borrow().is_empty() || self.batch.borrow().is_some() {
            return;
        }
        let viewed = self.viewed.borrow().clone();
        self.reload_rows(None);
        let Some(key) = self.current.borrow().clone() else {
            return;
        };
        if viewed.is_none() || self.view_of(&key) != viewed {
            self.show_key(&key);
        }
    }

    fn on_theme_changed(self: &Rc<Self>) {
        self.service.refresh_themes();
        self.refresh_banners();
        if !self.rows.borrow().is_empty() {
            self.schedule_preview();
        }
    }

    pub fn waiting_changes(&self) -> usize {
        let known = self.service.store().all().unwrap_or_default();
        let drafts = self.drafts.borrow();
        let mut waiting: HashSet<&str> = drafts
            .iter()
            .filter(|(key, draft)| draft.is_ready() || known.contains_key(*key))
            .map(|(key, _)| key.as_str())
            .collect();
        let batch = self.batch.borrow();
        let is_ready = self.editor.draft().is_some_and(|draft| draft.is_ready());
        if let Some(folders) = batch.as_ref().filter(|_| is_ready) {
            waiting.extend(folders.iter().filter_map(|folder| folder.to_str()));
        }
        waiting.len()
    }

    fn confirm_close(self: &Rc<Self>) {
        let body = count_text(
            "%d folder has changes that are not applied. They will be lost.",
            "%d folders have changes that are not applied. They will be lost.",
            self.waiting_changes(),
        );
        let question = Question {
            heading: &gettext("Close Without Applying?"),
            body: &body,
            accept: &gettext("Close Without Applying"),
            is_destructive: true,
        };
        let accepted = clone!(
            #[weak(rename_to = this)]
            self,
            move || {
                this.is_closing.set(true);
                this.window.close();
            }
        );
        question.ask(&self.window, accepted);
    }

    fn on_close(&self) {
        self.cancel_preview();
        if let Some(running) = self.regeneration_source.take() {
            running.remove();
            self.regeneration.replace(None);
        }
        if !self.window.is_fullscreen() {
            let (width, height) = self.window.default_size();
            self.service.remember_window(WindowState {
                width: width.into(),
                height: height.into(),
                maximized: self.window.is_maximized(),
            });
        }
    }

    pub fn show_permission_help(&self) {
        layout::permission_dialog().present(Some(&self.window));
    }

    fn sees_home(&self) -> bool {
        home_access(self.service.backend())
    }
}

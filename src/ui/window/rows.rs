use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, pango};

use super::MainWindow;
use crate::error::CusticonError;
use crate::i18n::gettext;
use crate::reports::{Customized, Status};
use crate::textutil::normalize_text;
use crate::ui::dialogs::alert_error;
use crate::ui::draft::Draft;
use crate::ui::format::{display_path, folder_name};
use crate::ui::messages::status_label;
use crate::ui::textures::texture_from_file;
use crate::ui::widgets::{horizontal, label, name_for_readers, set_margins, vertical};

const ICON_SIZE: u16 = 32;

#[derive(Debug)]
pub struct Row {
    pub key: String,
    pub check: gtk::CheckButton,
    search_text: String,
    widget: gtk::ListBoxRow,
}

#[derive(Debug, PartialEq)]
pub struct Signature {
    items: Vec<Customized>,
    pending: Option<(PathBuf, Option<String>)>,
    scale: u16,
    theme: String,
}

struct Content<'a> {
    texture: Option<gdk::Texture>,
    warning: Option<&'a str>,
    is_pending: bool,
}

impl Row {
    fn new(key: &str, content: &Content<'_>, choosing: bool) -> Self {
        let name = folder_name(Path::new(key));
        let place = display_path(Path::new(key));
        let check = gtk::CheckButton::builder()
            .valign(gtk::Align::Center)
            .visible(choosing)
            .build();
        name_for_readers(&check, &name);
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(false)
            .width_request(ICON_SIZE.into())
            .height_request(ICON_SIZE.into())
            .build();
        picture.set_paintable(content.texture.as_ref());
        let title = label(&name, &["heading"]);
        title.set_ellipsize(pango::EllipsizeMode::End);
        let tone = if content.warning.is_some() {
            "warning"
        } else {
            "dim-label"
        };
        let line = label(content.warning.unwrap_or(&place), &["caption", tone]);
        line.set_ellipsize(pango::EllipsizeMode::Middle);
        let text = vertical(0);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        text.append(&title);
        text.append(&line);
        let row = horizontal(10);
        set_margins(&row, 4, 4, 6);
        row.append(&check);
        row.append(&picture);
        row.append(&text);
        let widget = gtk::ListBoxRow::builder()
            .child(&row)
            .tooltip_text(key)
            .build();
        if content.is_pending {
            widget.add_css_class("pending");
        }
        Self {
            search_text: normalize_text(&format!("{name} {place}")),
            key: key.to_owned(),
            check,
            widget,
        }
    }
}

fn by_name(first: &Customized, second: &Customized) -> Ordering {
    let name = |item: &Customized| folder_name(Path::new(&item.entry.folder)).to_lowercase();
    name(first).cmp(&name(second))
}

impl MainWindow {
    pub(super) fn connect_list(self: &Rc<Self>) {
        let list = &self.layout.list;
        list.connect_row_selected(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, row| {
                if this.reloading.get() || this.choosing.get() {
                    return;
                }
                if let Some(key) = row.and_then(|row| this.key_of(row)) {
                    this.show_key(&key);
                    this.layout.split.set_show_content(true);
                }
            }
        ));
        list.connect_row_activated(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, row| this.on_row_activated(row)
        ));
        list.set_filter_func(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            true,
            move |row| this.row_matches(row)
        ));
        self.layout.search_entry.connect_search_changed(clone!(
            #[weak]
            list,
            move |_| list.invalidate_filter()
        ));
        self.layout
            .search_bar
            .connect_search_mode_enabled_notify(clone!(
                #[weak(rename_to = this)]
                self,
                move |bar| {
                    if !bar.is_search_mode() {
                        this.layout.search_entry.set_text("");
                        this.layout.list.invalidate_filter();
                    }
                }
            ));
        self.layout.choose_toggle.connect_toggled(clone!(
            #[weak(rename_to = this)]
            self,
            move |button| this.on_choosing_toggled(button.is_active())
        ));
    }

    fn key_of(&self, row: &gtk::ListBoxRow) -> Option<String> {
        let index = usize::try_from(row.index()).ok()?;
        let rows = self.rows.borrow();
        rows.get(index).map(|row| row.key.clone())
    }

    fn row_matches(&self, row: &gtk::ListBoxRow) -> bool {
        let query = normalize_text(self.layout.search_entry.text().trim());
        if query.is_empty() {
            return true;
        }
        let rows = self.rows.borrow();
        let index = usize::try_from(row.index()).ok();
        let known = index.and_then(|index| rows.get(index));
        known.is_none_or(|row| row.search_text.contains(&query))
    }

    fn on_row_activated(self: &Rc<Self>, row: &gtk::ListBoxRow) {
        if self.reloading.get() {
            return;
        }
        let Some(key) = self.key_of(row) else {
            return;
        };
        if self.choosing.get() {
            if let Some(check) = self.check_of(&key) {
                check.set_active(!check.is_active());
            }
            return;
        }
        if self.current.borrow().as_ref() != Some(&key) {
            self.show_key(&key);
        }
        self.layout.split.set_show_content(true);
    }

    pub fn check_of(&self, key: &str) -> Option<gtk::CheckButton> {
        let rows = self.rows.borrow();
        let row = rows.iter().find(|row| row.key == key);
        row.map(|row| row.check.clone())
    }

    fn on_choosing_toggled(self: &Rc<Self>, choosing: bool) {
        self.choosing.set(choosing);
        self.layout.list.set_selection_mode(if choosing {
            gtk::SelectionMode::None
        } else {
            gtk::SelectionMode::Single
        });
        let current = self.current.borrow().clone();
        let has_batch = self.batch.borrow().is_some();
        self.reloading.set(true);
        for row in self.rows.borrow().iter() {
            row.check.set_visible(choosing);
            let is_current = current.as_ref() == Some(&row.key);
            row.check.set_active(choosing && is_current && !has_batch);
        }
        self.reloading.set(false);
        if !choosing {
            self.batch.replace(None);
            self.reload(current.as_deref());
        }
    }

    pub(super) fn choosing_off(&self) {
        if self.choosing.get() {
            self.batch.replace(None);
            self.layout.choose_toggle.set_active(false);
        }
    }

    fn on_row_checked(self: &Rc<Self>) {
        if self.reloading.get() || !self.choosing.get() {
            return;
        }
        let checked: Vec<String> = {
            let rows = self.rows.borrow();
            let checked = rows.iter().filter(|row| row.check.is_active());
            checked.map(|row| row.key.clone()).collect()
        };
        match checked.as_slice() {
            [] => {}
            [key] => {
                self.show_key(key);
                self.layout.split.set_show_content(true);
            }
            keys => self.show_batch(keys.iter().map(PathBuf::from).collect()),
        }
    }

    pub(super) fn report_registry_error(&self, error: &CusticonError) {
        let message = error.to_string();
        let is_new = self.shown_error.borrow().as_ref() != Some(&message);
        if is_new {
            self.shown_error.replace(Some(message));
            let heading = gettext("Could Not Read the Saved Data");
            alert_error(&self.window, &heading, error);
        }
    }

    fn customized(&self) -> Vec<Customized> {
        match self.service.customized() {
            Ok(mut items) => {
                self.shown_error.replace(None);
                items.sort_by(by_name);
                items
            }
            Err(error) => {
                self.report_registry_error(&error);
                Vec::new()
            }
        }
    }

    pub fn reload(self: &Rc<Self>, select: Option<&str>) {
        if let Some(key) = self.reload_rows(select) {
            self.show_key(&key);
        }
    }

    pub(super) fn reload_rows(self: &Rc<Self>, select: Option<&str>) -> Option<String> {
        self.reloading.set(true);
        self.rebuild_rows();
        let selected = self.select_row(select);
        self.current.replace(selected.clone());
        let has_batch = self.batch.borrow().is_some();
        let page = if selected.is_some() || has_batch {
            super::layout::MAIN_PAGE
        } else {
            super::layout::EMPTY_PAGE
        };
        self.layout.stack.set_visible_child_name(page);
        self.reloading.set(false);
        selected
    }

    fn select_row(&self, wanted: Option<&str>) -> Option<String> {
        let current = self.current.borrow().clone();
        let (key, widget) = {
            let rows = self.rows.borrow();
            let find = |key: Option<&str>| rows.iter().find(|row| Some(row.key.as_str()) == key);
            let row = find(wanted)
                .or_else(|| find(current.as_deref()))
                .or_else(|| rows.first())?;
            (row.key.clone(), row.widget.clone())
        };
        self.layout.list.select_row(Some(&widget));
        Some(key)
    }

    fn rebuild_rows(self: &Rc<Self>) {
        let items = self.customized();
        if items.iter().any(|item| self.is_pending(&item.entry.folder)) {
            self.pending.replace(None);
        }
        let pending = self.pending.borrow().clone();
        let signature = Signature {
            pending: pending
                .as_ref()
                .map(|draft| (draft.folder.clone(), draft.glyph_name.clone())),
            scale: self.scale(),
            theme: self.service.current_theme(),
            items,
        };
        let is_same =
            !self.rows.borrow().is_empty() && self.rows_shown.borrow().as_ref() == Some(&signature);
        if !is_same {
            self.fill_rows(pending.as_ref(), &signature);
        }
        self.update_banners(&signature.items);
        self.rows_shown.replace(Some(signature));
    }

    fn fill_rows(self: &Rc<Self>, pending: Option<&Draft>, signature: &Signature) {
        self.rows.borrow_mut().clear();
        self.layout.list.remove_all();
        let scale = signature.scale;
        if let Some(key) = pending.and_then(|draft| draft.folder.to_str()) {
            let content = Content {
                texture: self.plain_texture(scale),
                warning: None,
                is_pending: true,
            };
            self.add_row(key, &content);
        }
        for Customized { entry, status } in &signature.items {
            let warning = status_label(*status);
            let content = Content {
                texture: self.row_texture(&entry.digest, scale),
                warning: warning.as_deref(),
                is_pending: false,
            };
            self.add_row(&entry.folder, &content);
        }
        let items = signature.items.iter();
        let used: HashSet<&str> = items.map(|item| item.entry.digest.as_str()).collect();
        self.row_textures
            .borrow_mut()
            .retain(|(digest, known), _| *known == scale && used.contains(digest.as_str()));
    }

    fn add_row(self: &Rc<Self>, key: &str, content: &Content<'_>) {
        let row = Row::new(key, content, self.choosing.get());
        row.check.connect_toggled(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.on_row_checked()
        ));
        let widget = row.widget.clone();
        self.rows.borrow_mut().push(row);
        self.layout.list.append(&widget);
    }

    fn row_texture(&self, digest: &str, scale: u16) -> Option<gdk::Texture> {
        let key = (digest.to_owned(), scale);
        if let Some(texture) = self.row_textures.borrow().get(&key) {
            return Some(texture.clone());
        }
        let path = self.service.store().icon_path(digest);
        let Ok(texture) = texture_from_file(&path, ICON_SIZE.saturating_mul(scale)) else {
            return self.plain_texture(scale);
        };
        self.row_textures.borrow_mut().insert(key, texture.clone());
        Some(texture)
    }

    fn plain_texture(&self, scale: u16) -> Option<gdk::Texture> {
        let path = self.service.folder_file(None).ok()?;
        let key = (path, scale);
        if let Some(texture) = self.plain_textures.borrow().get(&key) {
            return Some(texture.clone());
        }
        let texture = texture_from_file(&key.0, ICON_SIZE.saturating_mul(scale)).ok()?;
        self.plain_textures
            .borrow_mut()
            .insert(key, texture.clone());
        Some(texture)
    }

    pub(super) fn has_rows(&self) -> bool {
        !self.rows.borrow().is_empty()
    }

    pub(super) fn is_lost(status: Status) -> bool {
        matches!(status, Status::FolderMissing | Status::IconChanged)
    }
}

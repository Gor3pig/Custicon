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
    pub mark: gtk::Box,
    search_text: String,
    widget: gtk::ListBoxRow,
}

#[derive(Debug, PartialEq)]
pub struct Signature {
    items: Vec<Customized>,
    new: Vec<String>,
    scale: u16,
    theme: String,
}

struct Content<'a> {
    texture: Option<gdk::Texture>,
    warning: Option<&'a str>,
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
        let mark = gtk::Box::builder()
            .accessible_role(gtk::AccessibleRole::Img)
            .css_classes(["change-mark"])
            .valign(gtk::Align::Center)
            .margin_end(6)
            .tooltip_text(gettext("Changes not applied"))
            .visible(false)
            .build();
        name_for_readers(&mark, &gettext("Changes not applied"));
        let row = horizontal(10);
        set_margins(&row, 4, 4, 6);
        row.append(&check);
        row.append(&picture);
        row.append(&text);
        row.append(&mark);
        let widget = gtk::ListBoxRow::builder()
            .child(&row)
            .tooltip_text(key)
            .build();
        Self {
            search_text: normalize_text(&format!("{name} {place}")),
            key: key.to_owned(),
            check,
            mark,
            widget,
        }
    }
}

fn by_name(first: &str, second: &str) -> Ordering {
    let name = |key: &str| folder_name(Path::new(key)).to_lowercase();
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
                    this.keep_batch();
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
            self.keep_batch();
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
        if choosing && self.keep_batch() {
            self.reload(None);
        }
        self.choosing.set(choosing);
        self.layout.list.set_selection_mode(if choosing {
            gtk::SelectionMode::None
        } else {
            gtk::SelectionMode::Single
        });
        let current = self.current.borrow().clone();
        self.reloading.set(true);
        for row in self.rows.borrow().iter() {
            row.check.set_visible(choosing);
            let is_current = current.as_ref() == Some(&row.key);
            row.check.set_active(choosing && is_current);
        }
        self.reloading.set(false);
        if !choosing {
            self.batch.replace(None);
            self.reload(current.as_deref());
        }
        self.show_chosen();
        self.refresh_marks();
        self.refresh_bar();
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
        self.show_chosen();
        match checked.as_slice() {
            [] => {
                let current = self.current.borrow().clone();
                let first = || self.rows.borrow().first().map(|row| row.key.clone());
                if let Some(key) = current.or_else(first) {
                    self.show_key(&key);
                }
            }
            [key] => {
                let had_batch = self.batch.borrow().is_some();
                if had_batch {
                    self.batch.replace(Some(vec![PathBuf::from(key)]));
                    self.keep_batch();
                }
                self.show_key(key);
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
            Ok(items) => {
                self.shown_error.replace(None);
                items
            }
            Err(error) => {
                self.report_registry_error(&error);
                Vec::new()
            }
        }
    }

    pub fn reload(self: &Rc<Self>, select: Option<&str>) {
        let selected = self.reload_rows(select);
        if self.batch.borrow().is_some() {
            return;
        }
        if let Some(key) = selected {
            self.show_key(&key);
        }
    }

    pub(super) fn reload_rows(self: &Rc<Self>, select: Option<&str>) -> Option<String> {
        self.reloading.set(true);
        self.rebuild_rows();
        let has_batch = self.batch.borrow().is_some();
        let selected = if has_batch && !self.choosing.get() {
            self.layout.list.unselect_all();
            None
        } else {
            self.select_row(select)
        };
        self.current.replace(selected.clone());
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

    fn new_folders(&self, items: &[Customized]) -> Vec<String> {
        let known: HashSet<&str> = items
            .iter()
            .map(|item| item.entry.folder.as_str())
            .collect();
        let mut new: Vec<String> = self.drafts.borrow().keys().cloned().collect();
        let batch = self.batch.borrow();
        let folders = batch.iter().flatten();
        new.extend(folders.filter_map(|folder| folder.to_str().map(str::to_owned)));
        new.retain(|key| !known.contains(key.as_str()));
        new.sort();
        new.dedup();
        new
    }

    fn rebuild_rows(self: &Rc<Self>) {
        let items = self.customized();
        let signature = Signature {
            new: self.new_folders(&items),
            scale: self.scale(),
            theme: self.service.current_theme(),
            items,
        };
        let is_same =
            !self.rows.borrow().is_empty() && self.rows_shown.borrow().as_ref() == Some(&signature);
        if !is_same {
            self.fill_rows(&signature);
        }
        self.refresh_marks();
        self.update_banners(&signature.items);
        self.rows_shown.replace(Some(signature));
    }

    pub(super) fn refresh_marks(&self) {
        let drafts = self.drafts.borrow();
        let choosing = self.choosing.get();
        for row in self.rows.borrow().iter() {
            row.mark
                .set_visible(!choosing && drafts.contains_key(&row.key));
        }
    }

    pub fn mark_of(&self, key: &str) -> Option<bool> {
        let rows = self.rows.borrow();
        let row = rows.iter().find(|row| row.key == key);
        row.map(|row| row.mark.is_visible())
    }

    pub(super) fn show_chosen(&self) {
        let rows = self.rows.borrow();
        let count = rows.iter().filter(|row| row.check.is_active()).count();
        self.layout
            .show_chosen(self.choosing.get().then_some(count));
    }

    pub(super) fn keep_batch(&self) -> bool {
        let Some(folders) = self.batch.take() else {
            return false;
        };
        let Some(draft) = self.editor.draft() else {
            return false;
        };
        let known = self.customized_in(&folders);
        for folder in folders {
            let Some(key) = folder.to_str().map(str::to_owned) else {
                continue;
            };
            let is_known = known.contains(&key);
            let kept = Draft {
                folder,
                ..draft.clone()
            };
            if draft.is_ready() {
                self.drafts.borrow_mut().insert(key, kept);
            } else if !is_known {
                self.drafts.borrow_mut().entry(key).or_insert(kept);
            }
        }
        self.refresh_marks();
        true
    }

    fn fill_rows(self: &Rc<Self>, signature: &Signature) {
        let checked: HashSet<String> = {
            let rows = self.rows.borrow();
            let checked = rows.iter().filter(|row| row.check.is_active());
            checked.map(|row| row.key.clone()).collect()
        };
        self.rows.borrow_mut().clear();
        self.layout.list.remove_all();
        let scale = signature.scale;
        let new = signature.new.iter().map(|key| (key.as_str(), None));
        let known = signature.items.iter();
        let known = known.map(|item| (item.entry.folder.as_str(), Some(item)));
        let mut shown: Vec<(&str, Option<&Customized>)> = new.chain(known).collect();
        shown.sort_by(|(first, _), (second, _)| by_name(first, second));
        for (key, item) in shown {
            let warning = item.and_then(|item| status_label(item.status));
            let texture = match item {
                Some(item) => self.row_texture(&item.entry.digest, scale),
                None => self.plain_texture(scale),
            };
            let content = Content {
                texture,
                warning: warning.as_deref(),
            };
            self.add_row(key, &content, checked.contains(key));
        }
        self.show_chosen();
        let items = signature.items.iter();
        let used: HashSet<&str> = items.map(|item| item.entry.digest.as_str()).collect();
        self.row_textures
            .borrow_mut()
            .retain(|(digest, known), _| *known == scale && used.contains(digest.as_str()));
    }

    fn add_row(self: &Rc<Self>, key: &str, content: &Content<'_>, is_checked: bool) {
        let row = Row::new(key, content, self.choosing.get());
        row.check.set_active(is_checked);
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

    pub(super) fn is_lost(status: Status) -> bool {
        matches!(status, Status::FolderMissing | Status::IconChanged)
    }
}

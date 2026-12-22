use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};

use super::{MainWindow, Removal};
use crate::i18n::{count_text, fill, gettext, ngettext};
use crate::reports::{Reset, ResetReport, Status};
use crate::settings::Settings;
use crate::ui::dialogs::{Question, alert};
use crate::ui::draft::Draft;
use crate::ui::editor::Shown;
use crate::ui::format::{folder_name, is_portal_path};
use crate::ui::messages::{describe_error, reset_report_lines};

pub(super) fn name_of(folder: &str) -> String {
    folder_name(Path::new(folder))
}

pub(super) fn failure_lines(failures: &[(String, String)]) -> Vec<String> {
    let first = |message: &str| message.lines().next().unwrap_or_default().to_owned();
    failures
        .iter()
        .map(|(folder, message)| format!("{}: {}", name_of(folder), first(message)))
        .collect()
}

pub(super) fn folders_text(singular: &str, plural: &str, count: usize, manager: &str) -> String {
    let number = u32::try_from(count).unwrap_or(u32::MAX);
    fill(
        &ngettext(singular, plural, number),
        &[("%(count)d", &count.to_string()), ("%(manager)s", manager)],
    )
}

fn usable_folder(file: &gio::File) -> Option<PathBuf> {
    let path = file.path()?;
    let is_usable = !is_portal_path(&path) && path.to_str().is_some() && path.is_dir();
    is_usable.then_some(path)
}

impl MainWindow {
    pub(super) fn folder_text(&self, template: &str, folder: &str) -> String {
        fill(
            template,
            &[("%(folder)s", folder), ("%(manager)s", &self.manager)],
        )
    }

    fn real_path(&self, file: &gio::File) -> Option<PathBuf> {
        let Some(path) = file.path().filter(|path| !is_portal_path(path)) else {
            if self.sees_home() {
                self.alert_not_accessible();
            } else {
                self.show_permission_help();
            }
            return None;
        };
        if path.to_str().is_none() {
            self.alert_bad_name();
            return None;
        }
        Some(path)
    }

    fn alert_not_accessible(&self) {
        alert(
            &self.window,
            &gettext("Folder Not Accessible"),
            &gettext(
                "Custicon needs the real location of the folder. Choose a folder inside your home folder.",
            ),
        );
    }

    pub(super) fn choose_folders(self: &Rc<Self>) {
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Choose Folders"))
            .build();
        chooser.select_multiple_folders(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    if let Ok(model) = result {
                        let files: Vec<gio::File> = model.iter().flatten().collect();
                        this.open_files(&files);
                    }
                }
            ),
        );
    }

    pub fn open_files(self: &Rc<Self>, files: &[gio::File]) {
        let Some(path) = files.first().and_then(|file| self.real_path(file)) else {
            return;
        };
        if !path.is_dir() {
            alert(
                &self.window,
                &gettext("Not a Folder"),
                &gettext("Custicon customizes folders, not files."),
            );
        } else if files.len() > 1 {
            self.open_many(files);
        } else {
            self.add_folder(&path);
        }
    }

    fn open_many(self: &Rc<Self>, files: &[gio::File]) {
        let mut folders: Vec<PathBuf> = Vec::new();
        let mut ignored = 0;
        for file in files {
            match usable_folder(file) {
                Some(folder) if folders.contains(&folder) => {}
                Some(folder) => folders.push(folder),
                None => ignored += 1,
            }
        }
        if folders.is_empty() && !self.sees_home() {
            self.show_permission_help();
            return;
        }
        if ignored > 0 {
            self.toast(&count_text(
                "%d item ignored: not a usable folder",
                "%d items ignored: not usable folders",
                ignored,
            ));
        }
        self.add_folders(&folders);
    }

    pub fn add_folders(self: &Rc<Self>, folders: &[PathBuf]) {
        let mut resolved: Vec<PathBuf> = Vec::new();
        for folder in folders {
            if let Ok(real) = self.service.folder_key(folder)
                && !resolved.contains(&real)
            {
                resolved.push(real);
            }
        }
        if resolved.len() <= 1 {
            if let Some(folder) = resolved.first() {
                self.add_folder(folder);
            }
            return;
        }
        self.close_dialogs();
        self.keep_batch();
        self.choosing_off();
        self.batch.replace(Some(resolved.clone()));
        self.reload_rows(None);
        self.show_batch(resolved);
        self.editor.choose_button.grab_focus();
    }

    pub fn add_folder(self: &Rc<Self>, path: &Path) {
        self.close_dialogs();
        self.keep_batch();
        self.choosing_off();
        let folder = self.service.folder_key(path);
        let Some(folder) = folder.ok().filter(|folder| folder.to_str().is_some()) else {
            self.alert_not_accessible();
            return;
        };
        let key = folder.to_string_lossy().into_owned();
        if self.entry(&key).is_none() {
            let appearance = self.service.remembered_appearance();
            let draft = Draft::new(folder).with_appearance(&appearance);
            let mut drafts = self.drafts.borrow_mut();
            drafts.entry(key.clone()).or_insert(draft);
        }
        self.reload(Some(&key));
        self.layout.split.set_show_content(true);
    }

    pub(super) fn customized_in(&self, folders: &[PathBuf]) -> Vec<String> {
        match self.service.store().all() {
            Ok(known) => {
                let keys = folders.iter().filter_map(|folder| folder.to_str());
                keys.filter(|key| known.contains_key(*key))
                    .map(str::to_owned)
                    .collect()
            }
            Err(error) => {
                self.report_registry_error(&error);
                Vec::new()
            }
        }
    }

    pub(super) fn show_batch(self: &Rc<Self>, folders: Vec<PathBuf>) {
        let Some(first) = folders.first() else {
            return;
        };
        let is_growing = self.choosing.get() && self.batch.borrow().is_some();
        let kept = self.editor.draft().filter(|_| is_growing);
        let draft = match kept {
            Some(draft) => Draft {
                folder: first.clone(),
                ..draft
            },
            None => {
                let appearance = self.service.remembered_appearance();
                Draft::new(first).with_appearance(&appearance)
            }
        };
        let title = count_text("%d folder", "%d folders", folders.len());
        self.batch.replace(Some(folders));
        self.viewed.replace(None);
        self.layout.content_page.set_title(&title);
        self.editor.load(draft, &Shown::default());
        self.editor.set_suggestions(&[]);
        self.refresh_styles();
        self.refresh_bar();
        self.schedule_preview();
        if !self.choosing.get() {
            self.layout.split.set_show_content(true);
        }
    }

    pub(super) fn on_banner_action(self: &Rc<Self>) {
        let current = self.current.borrow().clone();
        let entry = current.as_deref().and_then(|key| self.entry(key));
        let is_missing =
            entry.is_some_and(|entry| self.service.status(&entry) == Status::FolderMissing);
        match current {
            Some(key) if is_missing => self.choose_new_location(key),
            Some(key) => self.apply_again(&key),
            None => {}
        }
    }

    fn apply_again(self: &Rc<Self>, key: &str) {
        let heading = gettext("Could Not Apply the Icon");
        let Some(entry) = self.entry(key) else {
            return;
        };
        let applied = Settings::from_stored(&entry.settings)
            .and_then(|settings| self.service.apply(Path::new(key), &settings));
        if self.try_or_alert(&heading, applied).is_some() {
            self.toast_applied(key);
            self.reload(Some(key));
        }
    }

    fn toast_applied(&self, key: &str) {
        self.toast(&self.folder_text(
            &gettext("Icon applied to “%(folder)s”. Press F5 in %(manager)s to see it."),
            &name_of(key),
        ));
    }

    fn choose_new_location(self: &Rc<Self>, old: String) {
        let chooser = gtk::FileDialog::builder()
            .title(gettext("Find the Folder"))
            .build();
        chooser.select_folder(
            Some(&self.window),
            gio::Cancellable::NONE,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    let folder = result.ok().and_then(|file| this.real_path(&file));
                    if let Some(folder) = folder {
                        this.relocate(&old, &folder);
                    }
                }
            ),
        );
    }

    pub fn relocate(self: &Rc<Self>, old: &str, folder: &Path) {
        let heading = gettext("Could Not Find the Folder");
        let moved = self.service.relocate(old, folder);
        if let Some(entry) = self.try_or_alert(&heading, moved) {
            self.forget_undo(std::slice::from_ref(&entry.folder));
            let waiting = self.drafts.borrow_mut().remove(old).map(|draft| Draft {
                folder: PathBuf::from(&entry.folder),
                ..draft
            });
            self.keep_waiting(&entry.folder, waiting);
            self.toast(&self.folder_text(
                &gettext(
                    "“%(folder)s” is back in the list. Press F5 in %(manager)s to see its icon.",
                ),
                &name_of(&entry.folder),
            ));
            self.reload(Some(&entry.folder));
        }
    }

    pub(super) fn apply(self: &Rc<Self>) {
        let Some(draft) = self.editor.draft() else {
            return;
        };
        let settings = draft.to_settings();
        let batch = self.batch.borrow().clone();
        if let Some(folders) = batch {
            self.apply_batch(&folders, &draft);
            return;
        }
        let heading = gettext("Could Not Apply the Icon");
        let applied = self.service.apply(&draft.folder, &settings);
        let Some(entry) = self.try_or_alert(&heading, applied) else {
            return;
        };
        self.service.remember_appearance(&settings);
        self.drafts.borrow_mut().remove(&entry.folder);
        self.forget_undo(std::slice::from_ref(&entry.folder));
        self.toast_applied(&entry.folder);
        self.reload(Some(&entry.folder));
    }

    fn apply_batch(self: &Rc<Self>, folders: &[PathBuf], draft: &Draft) {
        let settings = draft.to_settings();
        let report = self.service.apply_many(folders, &settings);
        let applied = report.applied.len();
        if applied > 0 {
            self.service.remember_appearance(&settings);
        }
        self.drop_drafts(&report.applied);
        self.forget_undo(&report.applied);
        let failed = report.failed.as_slice();
        for (folder, _) in failed {
            let draft = Draft {
                folder: PathBuf::from(folder),
                ..draft.clone()
            };
            self.drafts.borrow_mut().insert(folder.clone(), draft);
        }
        self.batch.replace(None);
        self.choosing_off();
        let first_failed = failed.first().map(|(folder, _)| folder);
        let shown = report.applied.first().or(first_failed);
        self.reload(shown.map(String::as_str));
        if failed.is_empty() {
            self.toast(&folders_text(
                "Icon applied to %(count)d folder. Press F5 in %(manager)s to see it.",
                "Icon applied to %(count)d folders. Press F5 in %(manager)s to see it.",
                applied,
                &self.manager,
            ));
            return;
        }
        let mut lines = vec![
            count_text("%d folder customized", "%d folders customized", applied),
            count_text(
                "%d folder could not be customized",
                "%d folders could not be customized",
                failed.len(),
            ),
        ];
        lines.extend(failure_lines(failed));
        let heading = gettext("Some Icons Could Not Be Applied");
        alert(&self.window, &heading, &lines.join("\n"));
    }

    pub fn ask_removal(self: &Rc<Self>) {
        let batch = self.batch.borrow().clone();
        if let Some(folders) = batch {
            self.confirm_remove_batch(&folders);
            return;
        }
        let Some(key) = self.current.borrow().clone() else {
            return;
        };
        let Some(entry) = self.entry(&key) else {
            return;
        };
        let name = name_of(&key);
        if !Self::is_lost(self.service.status(&entry)) {
            self.remove(&key, &name);
            return;
        }
        let question = Question {
            heading: &fill(&gettext("Forget “%s”?"), &[("%s", &name)]),
            body: &gettext(
                "Custicon will stop managing this folder. Its current icon is not changed.",
            ),
            accept: &gettext("Forget"),
            is_destructive: true,
        };
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || this.remove(&key, &name)
            ),
        );
    }

    fn confirm_remove_batch(self: &Rc<Self>, folders: &[PathBuf]) {
        let keys = self.customized_in(folders);
        if keys.is_empty() {
            return;
        }
        let mut body = gettext(
            "The folders will get back the icon they had before Custicon. Their content is not modified.",
        );
        let ignored = folders.len() - keys.len();
        if ignored > 0 {
            body.push_str("\n\n");
            body.push_str(&count_text(
                "%d folder without a Custicon icon is left alone.",
                "%d folders without a Custicon icon are left alone.",
                ignored,
            ));
        }
        let question = Question {
            heading: &count_text(
                "Remove the Icon of %d Folder?",
                "Remove the Icons of %d Folders?",
                keys.len(),
            ),
            body: &body,
            accept: &gettext("Remove"),
            is_destructive: true,
        };
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || this.remove_many(&keys)
            ),
        );
    }

    pub(super) fn drop_drafts(&self, folders: &[String]) {
        let mut drafts = self.drafts.borrow_mut();
        drafts.retain(|key, _| !folders.contains(key));
    }

    fn removal(&self, key: &str) -> Option<Removal> {
        Some(Removal {
            snapshot: self.service.snapshot(key).ok().flatten()?,
            waiting: self.drafts.borrow().get(key).cloned(),
        })
    }

    fn keep_waiting(&self, key: &str, waiting: Option<Draft>) {
        let mut drafts = self.drafts.borrow_mut();
        if drafts.get(key).is_some_and(Draft::is_ready) {
            return;
        }
        match waiting {
            Some(draft) => drafts.insert(key.to_owned(), draft),
            None => drafts.remove(key),
        };
    }

    fn back_to_list(&self) {
        if self.layout.split.is_collapsed() {
            self.layout.split.set_show_content(false);
        }
    }

    fn remove(self: &Rc<Self>, key: &str, name: &str) {
        let removal = self.removal(key);
        let heading = gettext("Could Not Remove the Icon");
        let removed = self.service.reset(Path::new(key));
        let Some(outcome) = self.try_or_alert(&heading, removed) else {
            return;
        };
        self.drafts.borrow_mut().remove(key);
        let named = |template: String| fill(&template, &[("%s", name)]);
        match outcome {
            Reset::Unknown => self.toast(&named(gettext("“%s” was no longer in the list."))),
            Reset::KeptUserIcon => self.toast(&named(gettext(
                "“%s”: the icon you chose outside Custicon was kept.",
            ))),
            Reset::FolderMissing => self.toast(&named(gettext("“%s” was forgotten."))),
            Reset::Restored => {
                self.toast_removed(&[key], removal.into_iter().collect());
            }
        }
        self.reload(None);
        self.back_to_list();
    }

    fn toast_removed(self: &Rc<Self>, folders: &[&str], removals: Vec<Removal>) {
        if removals.is_empty() {
            self.toast(&self.removal_title(folders));
        }
        self.toast_undo(removals);
    }

    fn remove_many(self: &Rc<Self>, keys: &[String]) {
        let mut removals: Vec<Removal> = keys.iter().filter_map(|key| self.removal(key)).collect();
        let folders: Vec<PathBuf> = keys.iter().map(PathBuf::from).collect();
        let report = self.service.reset_many(&folders);
        self.drop_drafts(&report.restored);
        self.drop_drafts(&report.kept);
        self.drop_drafts(&report.missing);
        self.batch.replace(None);
        self.choosing_off();
        self.reload(None);
        self.back_to_list();
        removals.retain(|removal| {
            let mut restored = report.restored.iter();
            restored.any(|folder| folder == removal.folder())
        });
        let is_partial = !report.failed.as_slice().is_empty()
            || !report.kept.is_empty()
            || !report.missing.is_empty();
        if is_partial {
            self.alert_removed(&report);
        }
        if !is_partial || !removals.is_empty() {
            let restored: Vec<&str> = report.restored.iter().map(String::as_str).collect();
            self.toast_removed(&restored, removals);
        }
    }

    fn alert_removed(&self, report: &ResetReport) {
        let mut body = reset_report_lines(report).join("\n");
        if !report.restored.is_empty() {
            body.push_str("\n\n");
            body.push_str(&self.see_in_manager());
        }
        alert(&self.window, &gettext("Icons Removed"), &body);
    }

    pub(super) fn undo_removals(self: &Rc<Self>, removals: Vec<Removal>) {
        let mut folders: Vec<String> = Vec::new();
        let mut failed: Vec<Removal> = Vec::new();
        let mut failures: Vec<String> = Vec::new();
        for removal in removals {
            match self.service.restore(&removal.snapshot) {
                Ok(entry) => {
                    self.keep_waiting(&entry.folder, removal.waiting);
                    folders.push(entry.folder);
                }
                Err(error) => {
                    let error = describe_error(&error);
                    failures.push(format!("{}: {error}", name_of(removal.folder())));
                    failed.push(removal);
                }
            }
        }
        if !folders.is_empty() {
            self.reload(folders.first().map(String::as_str));
        }
        if !failures.is_empty() {
            self.toast_undo(failed);
            let heading = gettext("Could Not Restore the Icon");
            alert(&self.window, &heading, &failures.join("\n"));
            return;
        }
        self.toast(&match folders.as_slice() {
            [folder] => self.folder_text(
                &gettext("Icon restored on “%(folder)s”. Press F5 in %(manager)s to see it."),
                &name_of(folder),
            ),
            folders => folders_text(
                "Icon restored on %(count)d folder. Press F5 in %(manager)s to see it.",
                "Icon restored on %(count)d folders. Press F5 in %(manager)s to see it.",
                folders.len(),
                &self.manager,
            ),
        });
    }

    pub(super) fn confirm_reset_all(self: &Rc<Self>) {
        let is_empty = self.service.store().all().is_ok_and(|all| all.is_empty());
        if is_empty {
            self.toast(&gettext("There are no customized folders."));
            return;
        }
        let question = Question {
            heading: &gettext("Remove All Icons?"),
            body: &gettext(
                "Every customized folder gets back the icon it had before Custicon. The content of the folders is not modified.",
            ),
            accept: &gettext("Remove All"),
            is_destructive: true,
        };
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    let heading = gettext("Could Not Remove the Icons");
                    let removed = this.service.reset_all();
                    if let Some(report) = this.try_or_alert(&heading, removed) {
                        this.drop_drafts(&report.restored);
                        this.drop_drafts(&report.kept);
                        this.drop_drafts(&report.missing);
                        this.reload(None);
                        this.alert_removed(&report);
                    }
                }
            ),
        );
    }
}

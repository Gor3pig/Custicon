use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gio;
use gtk::glib::{self, clone};

use super::MainWindow;
use super::folders::failure_lines;
use crate::i18n::{count_text, fill, gettext};
use crate::preferences::MAX_STYLE_NAME;
use crate::reports::RestoreReport;
use crate::ui::dialogs::{Question, alert};
use crate::ui::format::folder_name;
use crate::ui::messages::{backup_summary_lines, restore_report_lines};
use crate::ui::sets::SetsDialog;

type FileResult = std::result::Result<gio::File, glib::Error>;

fn today() -> String {
    let now = glib::DateTime::now_local();
    let date = now.and_then(|now| now.format("%Y-%m-%d"));
    date.map(String::from).unwrap_or_default()
}

impl MainWindow {
    fn choose_file(
        self: &Rc<Self>,
        title: &str,
        new_name: Option<&str>,
        chosen: impl FnOnce(&Rc<Self>, Option<PathBuf>) + 'static,
    ) {
        let chooser = gtk::FileDialog::builder().title(title).build();
        let done = clone!(
            #[weak(rename_to = this)]
            self,
            move |result: FileResult| {
                if let Ok(file) = result {
                    chosen(&this, gtk::prelude::FileExt::path(&file));
                }
            }
        );
        if let Some(name) = new_name {
            chooser.set_initial_name(Some(name));
            chooser.save(Some(&self.window), gio::Cancellable::NONE, done);
        } else {
            chooser.open(Some(&self.window), gio::Cancellable::NONE, done);
        }
    }

    fn alert_no_location(&self, heading: &str) {
        let body = gettext("Choose a location on this computer.");
        alert(&self.window, heading, &body);
    }

    fn alert_no_file(&self, heading: &str) {
        let body = gettext("Choose a file on this computer.");
        alert(&self.window, heading, &body);
    }

    pub(super) fn refresh_styles(&self) {
        let styles = self.service.styles();
        let names: Vec<String> = styles.into_iter().map(|style| style.name).collect();
        self.editor.set_styles(&names);
    }

    pub(super) fn apply_style(&self, name: &str) {
        let styles = self.service.styles();
        let style = styles.iter().find(|style| style.name == name);
        if let (Some(draft), Some(style)) = (self.editor.draft(), style) {
            self.editor.show(draft.with_appearance(&style.appearance));
        }
    }

    pub(super) fn delete_style(&self, name: &str) {
        let heading = gettext("Could Not Delete the Style");
        let deleted = self.service.delete_style(name);
        if self.try_or_alert(&heading, deleted).is_some() {
            self.refresh_styles();
            self.toast(&fill(&gettext("Style “%s” deleted."), &[("%s", name)]));
        }
    }

    pub(super) fn save_style(self: &Rc<Self>) {
        let Some(draft) = self.editor.draft() else {
            return;
        };
        let entry = gtk::Entry::builder()
            .max_length(i32::try_from(MAX_STYLE_NAME).unwrap_or(0))
            .activates_default(true)
            .placeholder_text(gettext("Style name"))
            .build();
        let question = Question {
            heading: &gettext("Save Style"),
            body: &gettext("Give a name to the current appearance to reuse it for other folders."),
            accept: &gettext("Save"),
            is_destructive: false,
        };
        let appearance = draft.appearance();
        question.ask_text(
            &self.window,
            &entry,
            clone!(
                #[weak(rename_to = this)]
                self,
                move |name| {
                    let heading = gettext("Could Not Save the Style");
                    let saved = this.service.save_style(&name, &appearance);
                    if this.try_or_alert(&heading, saved).is_some() {
                        this.refresh_styles();
                        let title = gettext("Style “%s” saved.");
                        this.toast(&fill(&title, &[("%s", name.trim())]));
                    }
                }
            ),
        );
    }

    pub(super) fn export_styles(self: &Rc<Self>) {
        if self.service.styles().is_empty() {
            self.toast(&gettext("There are no styles to export."));
            return;
        }
        let name = Some("custicon-styles.json");
        self.choose_file(&gettext("Export Styles"), name, |this, path| {
            let heading = gettext("Could Not Export the Styles");
            let Some(path) = path else {
                this.alert_no_location(&heading);
                return;
            };
            this.export_styles_to(&path);
        });
    }

    pub fn export_styles_to(&self, path: &Path) {
        let heading = gettext("Could Not Export the Styles");
        let exported = self.service.export_styles(path);
        if let Some(count) = self.try_or_alert(&heading, exported) {
            self.toast(&count_text(
                "%d style exported.",
                "%d styles exported.",
                count,
            ));
        }
    }

    pub(super) fn import_styles(self: &Rc<Self>) {
        self.choose_file(&gettext("Import Styles"), None, |this, path| {
            let heading = gettext("Could Not Import the Styles");
            let Some(path) = path else {
                this.alert_no_file(&heading);
                return;
            };
            this.import_styles_from(&path);
        });
    }

    pub fn import_styles_from(&self, path: &Path) {
        let heading = gettext("Could Not Import the Styles");
        let outcome = self.service.import_styles(path);
        let Some((imported, rejected)) = self.try_or_alert(&heading, outcome) else {
            return;
        };
        self.refresh_styles();
        self.toast(&if rejected > 0 {
            fill(
                &gettext("%(imported)d imported, %(ignored)d ignored because they are not valid"),
                &[
                    ("%(imported)d", &imported.to_string()),
                    ("%(ignored)d", &rejected.to_string()),
                ],
            )
        } else {
            count_text("%d style imported.", "%d styles imported.", imported)
        });
    }

    pub(super) fn backup_settings(self: &Rc<Self>) {
        let name = format!("custicon-{}.json", today());
        self.choose_file(&gettext("Save Settings"), Some(&name), |this, path| {
            let heading = gettext("Could Not Save the Settings");
            let Some(path) = path else {
                this.alert_no_location(&heading);
                return;
            };
            this.backup_to(&path);
        });
    }

    pub fn backup_to(&self, path: &Path) {
        let heading = gettext("Could Not Save the Settings");
        let saved = self.service.export_backup(path);
        if let Some(summary) = self.try_or_alert(&heading, saved) {
            let saved = fill(
                &gettext("The file “%s” was saved."),
                &[("%s", &folder_name(path))],
            );
            let summary = backup_summary_lines(&summary).join("\n");
            let note = gettext("The file only holds paths and settings, never images.");
            let body = format!("{saved}\n\n{summary}\n\n{note}");
            alert(&self.window, &gettext("Settings Saved"), &body);
        }
    }

    pub(super) fn restore_settings(self: &Rc<Self>) {
        self.choose_file(&gettext("Restore Settings"), None, |this, path| {
            let heading = gettext("Could Not Restore the Settings");
            let Some(path) = path else {
                this.alert_no_file(&heading);
                return;
            };
            this.confirm_restore(path);
        });
    }

    pub fn confirm_restore(self: &Rc<Self>, path: PathBuf) {
        let heading = gettext("Could Not Restore the Settings");
        let count = self.service.inspect_backup(&path);
        let Some(count) = self.try_or_alert(&heading, count) else {
            return;
        };
        let question = Question {
            heading: &gettext("Restore the Settings?"),
            body: &count_text(
                "The icon of %d folder will be regenerated with the settings of the file. Folders that no longer exist are ignored. Your current styles are kept and completed.",
                "The icons of %d folders will be regenerated with the settings of the file. Folders that no longer exist are ignored. Your current styles are kept and completed.",
                count,
            ),
            accept: &gettext("Restore"),
            is_destructive: true,
        };
        question.ask(
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || this.restore_from(&path)
            ),
        );
    }

    fn restore_from(self: &Rc<Self>, path: &Path) {
        let heading = gettext("Could Not Restore the Settings");
        let restored = self.service.import_backup(path);
        if let Some(report) = self.try_or_alert(&heading, restored) {
            self.drop_drafts(&report.restored);
            self.forget_undo(&report.restored);
            self.choosing_off();
            self.reload(None);
            self.refresh_styles();
            self.show_restore_report(&report);
        }
    }

    pub fn show_restore_report(&self, report: &RestoreReport) {
        let mut parts = vec![restore_report_lines(report).join("\n")];
        let failed = report.failed.as_slice();
        if !failed.is_empty() {
            parts.push(failure_lines(failed).join("\n"));
        }
        if !report.restored.is_empty() {
            parts.push(self.see_in_manager());
        }
        parts.retain(|part| !part.is_empty());
        let body = if parts.is_empty() {
            gettext("The file contained nothing to restore.")
        } else {
            parts.join("\n\n")
        };
        alert(&self.window, &gettext("Restoration Finished"), &body);
    }

    pub fn open_sets(self: &Rc<Self>) {
        let changed = clone!(
            #[weak(rename_to = this)]
            self,
            move || this.refresh_banners()
        );
        let service = Rc::clone(&self.service);
        let sets = SetsDialog::new(&self.window, service, Box::new(changed));
        adw::prelude::AdwDialogExt::present(&sets.dialog, Some(&self.window));
        self.sets.replace(Rc::downgrade(&sets));
    }
}

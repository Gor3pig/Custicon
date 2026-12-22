use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};

use super::MainWindow;
use super::folders::{failure_lines, name_of};
use crate::i18n::{count_text, fill, gettext};
use crate::reports::{Customized, Problem, RegenerationReport, Repair};
use crate::ui::dialogs::{Question, alert, choose, set_accept};
use crate::ui::messages::{report_lines, status_label};
use crate::ui::widgets::{label, vertical, wrapped_label};

const REPAIRS: [Repair; 3] = [Repair::Regenerate, Repair::TakeBack, Repair::Forget];

type Checks = Vec<(String, gtk::CheckButton)>;

fn repair_text(action: Repair) -> String {
    match action {
        Repair::Regenerate => gettext("Regenerate the icon"),
        Repair::TakeBack => gettext("Take back the Custicon icon (replaces the one you chose)"),
        Repair::Forget => gettext("Forget this folder (there is no icon to restore)"),
    }
}

fn repair_choices(problems: &[Problem]) -> (gtk::Box, Checks) {
    let content = vertical(6);
    let mut checks = Checks::new();
    for action in REPAIRS {
        let mut group = problems
            .iter()
            .filter(|problem| problem.action == action)
            .peekable();
        let Some(first) = group.peek() else {
            continue;
        };
        let title = status_label(first.status).unwrap_or_default();
        let title = label(&title, &["heading"]);
        title.set_margin_top(8);
        content.append(&title);
        for problem in group {
            let name = label(&name_of(&problem.folder), &[]);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            let text = vertical(0);
            text.append(&name);
            text.append(&wrapped_label(
                &repair_text(action),
                &["dim-label", "caption"],
            ));
            let check = gtk::CheckButton::builder()
                .active(action == Repair::Regenerate)
                .child(&text)
                .build();
            content.append(&check);
            checks.push((problem.folder.clone(), check));
        }
    }
    (content, checks)
}

fn checked(checks: &Checks) -> Vec<String> {
    let active = checks.iter().filter(|(_, check)| check.is_active());
    active.map(|(folder, _)| folder.clone()).collect()
}

fn show_checked(dialog: &adw::AlertDialog, checks: &Checks) {
    let count = checked(checks).len();
    let label = if count > 0 {
        count_text("Repair %d Folder", "Repair %d Folders", count)
    } else {
        gettext("Repair")
    };
    set_accept(dialog, &label, count > 0);
}

impl MainWindow {
    pub(super) fn update_banners(&self, items: &[Customized]) {
        let is_outdated = !self.service.outdated(items).is_empty();
        self.layout.outdated_banner.set_revealed(is_outdated);
        let count = self.service.problems(items).len();
        if count > 0 {
            let title = count_text("%d folder to check", "%d folders to check", count);
            self.layout.problems_banner.set_title(&title);
        }
        self.layout.problems_banner.set_revealed(count > 0);
    }

    pub(super) fn refresh_banners(&self) {
        self.update_banners(&self.service.customized().unwrap_or_default());
    }

    pub fn open_repair(self: &Rc<Self>) {
        let heading = gettext("Could Not Read the Saved Data");
        let Some(items) = self.try_or_alert(&heading, self.service.customized()) else {
            return;
        };
        let problems = self.service.problems(&items);
        if problems.is_empty() {
            self.toast(&gettext("Nothing needs to be repaired."));
            self.layout.problems_banner.set_revealed(false);
            return;
        }
        let question = Question {
            heading: &gettext("Repair Folders"),
            body: &gettext(
                "Choose what Custicon should do. Nothing is changed until you click Repair.",
            ),
            accept: &gettext("Repair"),
            is_destructive: false,
        };
        let dialog = question.dialog();
        let (content, checks) = repair_choices(&problems);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(320)
            .child(&content)
            .build();
        dialog.set_extra_child(Some(&scrolled));
        show_checked(&dialog, &checks);
        let boxes: Vec<gtk::CheckButton> = checks.iter().map(|(_, check)| check.clone()).collect();
        let checks = Rc::new(checks);
        for check in boxes {
            let known = Rc::downgrade(&checks);
            check.connect_toggled(clone!(
                #[weak]
                dialog,
                move |_| {
                    if let Some(checks) = known.upgrade() {
                        show_checked(&dialog, &checks);
                    }
                }
            ));
        }
        choose(
            &dialog,
            &self.window,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || this.repair(&checked(&checks))
            ),
        );
    }

    fn repair(self: &Rc<Self>, folders: &[String]) {
        let heading = gettext("Could Not Repair the Folders");
        let Some(report) = self.try_or_alert(&heading, self.service.repair(folders)) else {
            return;
        };
        let failed = report.failed.as_slice();
        let repaired = report.regenerated.len() + report.taken_back.len();
        self.toast(&fill(
            &gettext(
                "%(repaired)d repaired, %(forgotten)d forgotten, %(failed)d failed. Press F5 in %(manager)s to see the changes.",
            ),
            &[
                ("%(repaired)d", &repaired.to_string()),
                ("%(forgotten)d", &report.forgotten.len().to_string()),
                ("%(failed)d", &failed.len().to_string()),
                ("%(manager)s", &self.manager),
            ],
        ));
        let current = self.current.borrow().clone();
        self.reload(current.as_deref());
        if !failed.is_empty() {
            alert(
                &self.window,
                &gettext("Some Folders Could Not Be Repaired"),
                &failure_lines(failed).join("\n"),
            );
        }
    }

    pub(super) fn start_regeneration(self: &Rc<Self>) {
        if self.regeneration.borrow().is_some() {
            return;
        }
        let entries: Vec<_> = match self.service.store().all() {
            Ok(entries) => entries.into_values().collect(),
            Err(error) => {
                self.report_registry_error(&error);
                return;
            }
        };
        if entries.is_empty() {
            self.toast(&gettext("There are no customized folders to regenerate."));
            return;
        }
        self.service.refresh_themes();
        let waiting = (entries.into_iter(), RegenerationReport::default());
        self.regeneration.replace(Some(waiting));
        self.layout.regenerate_button.set_sensitive(false);
        let source = glib::idle_add_local(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || this.regeneration_step()
        ));
        self.regeneration_source.replace(Some(source));
    }

    fn regeneration_step(self: &Rc<Self>) -> glib::ControlFlow {
        if let Some((waiting, report)) = self.regeneration.borrow_mut().as_mut()
            && let Some(entry) = waiting.next()
        {
            self.service.regenerate(&entry, report);
            return glib::ControlFlow::Continue;
        }
        self.regeneration_source.take();
        self.layout.regenerate_button.set_sensitive(true);
        if let Some((_, report)) = self.regeneration.take() {
            if self.has_unsaved_changes() {
                self.reload_rows(None);
            } else {
                self.reload(None);
            }
            self.show_regeneration(&report);
        }
        glib::ControlFlow::Break
    }

    pub fn show_regeneration(&self, report: &RegenerationReport) {
        let lines = report_lines(report);
        let mut body = if lines.is_empty() {
            gettext("Nothing needed to be updated.")
        } else {
            lines.join("\n")
        };
        if !report.updated.is_empty() {
            body.push_str("\n\n");
            body.push_str(&self.see_in_manager());
        }
        alert(&self.window, &gettext("Regeneration Complete"), &body);
    }
}

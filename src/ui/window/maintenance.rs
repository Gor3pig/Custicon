use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};

use super::folders::{failure_lines, folders_text, name_of};
use super::{MainWindow, Regeneration};
use crate::i18n::{count_text, fill, gettext};
use crate::reports::{Customized, Problem, RegenerationReport, Repair};
use crate::ui::dialogs::alert;
use crate::ui::messages::{report_lines, status_label};
use crate::ui::widgets::{choice_header, set_margins, vertical, vertical_scroll, wrapped_label};

const REPAIRS: [Repair; 3] = [Repair::Regenerate, Repair::TakeBack, Repair::Forget];

type Checks = Vec<(String, gtk::CheckButton)>;

fn repair_text(action: Repair) -> String {
    match action {
        Repair::Regenerate => gettext("Regenerate the icon"),
        Repair::TakeBack => gettext("Take back the Custicon icon (replaces the one you chose)"),
        Repair::Forget => gettext("Forget this folder (there is no icon to restore)"),
    }
}

fn repair_choices(problems: &[Problem], content: &gtk::Box) -> Checks {
    let mut checks = Checks::new();
    for action in REPAIRS {
        let mut concerned = problems
            .iter()
            .filter(|problem| problem.action == action)
            .peekable();
        let Some(first) = concerned.peek() else {
            continue;
        };
        let title = status_label(first.status).unwrap_or_default();
        let group = adw::PreferencesGroup::builder().title(title).build();
        for problem in concerned {
            let check = gtk::CheckButton::builder()
                .active(action == Repair::Regenerate)
                .valign(gtk::Align::Center)
                .build();
            let row = adw::ActionRow::builder()
                .title(name_of(&problem.folder))
                .use_markup(false)
                .subtitle(repair_text(action))
                .tooltip_text(&problem.folder)
                .activatable_widget(&check)
                .build();
            row.add_prefix(&check);
            group.add(&row);
            checks.push((problem.folder.clone(), check));
        }
        content.append(&group);
    }
    checks
}

fn checked(checks: &Checks) -> Vec<String> {
    let active = checks.iter().filter(|(_, check)| check.is_active());
    active.map(|(folder, _)| folder.clone()).collect()
}

fn show_checked(button: &gtk::Button, checks: &Checks) {
    let count = checked(checks).len();
    button.set_label(&if count > 0 {
        count_text("Repair %d Folder", "Repair %d Folders", count)
    } else {
        gettext("Repair")
    });
    button.set_sensitive(count > 0);
}

impl MainWindow {
    pub(super) fn update_banners(&self, items: &[Customized]) {
        {
            let mut alerts = self.alerts.borrow_mut();
            alerts.outdated = !self.service.outdated(items).is_empty();
            alerts.problems = self.service.problems(items).len();
        }
        self.refresh_notice();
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
            self.update_banners(&items);
            return;
        }
        let dialog = adw::Dialog::builder()
            .title(gettext("Repair Folders"))
            .content_width(480)
            .follows_content_size(false)
            .build();
        let (header, accept) = choice_header(&dialog, &gettext("Repair"), &gettext("Cancel"));
        let content = vertical(18);
        set_margins(&content, 12, 18, 18);
        content.append(&wrapped_label(
            &gettext("Choose what Custicon should do. Nothing is changed until you click Repair."),
            &[],
        ));
        let checks = Rc::new(repair_choices(&problems, &content));
        let scrolled = vertical_scroll(&content);
        scrolled.set_propagate_natural_height(true);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&scrolled));
        dialog.set_child(Some(&view));
        show_checked(&accept, &checks);
        for (_, check) in checks.iter() {
            let known = Rc::downgrade(&checks);
            check.connect_toggled(clone!(
                #[weak]
                accept,
                move |_| {
                    if let Some(checks) = known.upgrade() {
                        show_checked(&accept, &checks);
                    }
                }
            ));
        }
        accept.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            dialog,
            move |_| {
                dialog.close();
                this.repair(&checked(&checks));
            }
        ));
        dialog.present(Some(&self.window));
    }

    fn repair(self: &Rc<Self>, folders: &[String]) {
        let heading = gettext("Could Not Repair the Folders");
        let Some(report) = self.try_or_alert(&heading, self.service.repair(folders)) else {
            return;
        };
        self.drop_drafts(&report.forgotten);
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
        let total = entries.len();
        self.regeneration.replace(Some(Regeneration {
            waiting: entries.into_iter(),
            report: RegenerationReport::default(),
            total,
        }));
        self.enable_regeneration(false);
        self.refresh_notice();
        self.layout.show_progress(0, total);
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
        if let Some(running) = self.regeneration.borrow_mut().as_mut()
            && let Some(entry) = running.waiting.next()
        {
            match self.service.store().get(&entry.folder) {
                Ok(Some(entry)) => self.service.regenerate(&entry, &mut running.report),
                Ok(None) => {}
                Err(error) => running.report.failed.record(entry.folder, error),
            }
            let done = running.total - running.waiting.len();
            self.layout.show_progress(done, running.total);
            return glib::ControlFlow::Continue;
        }
        self.regeneration_source.take();
        self.enable_regeneration(true);
        self.layout.progress.set_reveal_child(false);
        if let Some(finished) = self.regeneration.take() {
            self.reload(None);
            self.show_regeneration(&finished.report);
        }
        glib::ControlFlow::Break
    }

    pub fn show_regeneration(&self, report: &RegenerationReport) {
        if report.skipped.is_empty() && report.failed.as_slice().is_empty() {
            self.toast(&match report.updated.len() {
                0 => gettext("Nothing needed to be updated."),
                count => folders_text(
                    "%(count)d icon updated. Press F5 in %(manager)s to see the changes.",
                    "%(count)d icons updated. Press F5 in %(manager)s to see the changes.",
                    count,
                    &self.manager,
                ),
            });
            return;
        }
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

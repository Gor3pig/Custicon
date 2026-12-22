use crate::error::CusticonError;
use crate::i18n::{count_text, gettext};
use crate::reports::{BackupSummary, RegenerationReport, ResetReport, RestoreReport, Status};

pub fn describe_error(error: &CusticonError) -> String {
    let summary = match error {
        CusticonError::IconNotFound(_) => {
            gettext("An icon that is needed was not found in your icon theme.")
        }
        CusticonError::InvalidIcon(_) => gettext("An icon file could not be read."),
        CusticonError::InvalidSettings(_) => gettext("These settings are not valid."),
        CusticonError::Folder(_) => gettext("This is not a usable folder."),
        CusticonError::Metadata(_) => gettext(
            "The new icon could not be recorded for this folder. Check that Custicon can access it.",
        ),
        CusticonError::Store(_) => gettext("Custicon could not save its data."),
        CusticonError::IconSet(_) => gettext("This icon set could not be used."),
    };
    format!("{summary}\n\n{error}")
}

pub fn status_label(status: Status) -> Option<String> {
    match status {
        Status::Ok => None,
        Status::FolderMissing => Some(gettext("Folder not found")),
        Status::IconChanged => Some(gettext("Icon changed outside Custicon")),
        Status::IconFileMissing => Some(gettext("Icon file missing")),
        Status::Unreadable => Some(gettext("Metadata unreadable")),
    }
}

pub fn status_banner(status: Status) -> Option<String> {
    match status {
        Status::Ok => None,
        Status::FolderMissing => Some(gettext("This folder no longer exists.")),
        Status::IconChanged => Some(gettext(
            "This icon was replaced outside Custicon: Custicon no longer touches it.",
        )),
        Status::IconFileMissing => Some(gettext("The icon file of this folder is missing.")),
        Status::Unreadable => Some(gettext("The metadata of this folder cannot be read.")),
    }
}

pub fn banner_action(status: Status) -> Option<String> {
    match status {
        Status::IconChanged => Some(gettext("Take Back the Custicon Icon")),
        Status::IconFileMissing => Some(gettext("Regenerate the Icon")),
        Status::FolderMissing => Some(gettext("Find the Folder…")),
        Status::Ok | Status::Unreadable => None,
    }
}

fn filled(lines: impl IntoIterator<Item = (usize, String)>) -> Vec<String> {
    let used = lines.into_iter().filter(|(count, _)| *count > 0);
    used.map(|(_, line)| line).collect()
}

pub fn reset_report_lines(report: &ResetReport) -> Vec<String> {
    let [restored, kept, missing] = [&report.restored, &report.kept, &report.missing].map(Vec::len);
    let failed = report.failed.as_slice().len();
    filled([
        (restored, count_removed(restored)),
        (
            kept,
            count_text(
                "%d icon kept because you changed it outside Custicon",
                "%d icons kept because you changed them outside Custicon",
                kept,
            ),
        ),
        (
            missing,
            count_text(
                "%d folder not found and forgotten",
                "%d folders not found and forgotten",
                missing,
            ),
        ),
        (
            failed,
            count_text(
                "%d icon could not be removed",
                "%d icons could not be removed",
                failed,
            ),
        ),
    ])
}

fn count_removed(count: usize) -> String {
    count_text("%d icon removed", "%d icons removed", count)
}

pub fn backup_summary_lines(summary: &BackupSummary) -> Vec<String> {
    vec![
        count_text(
            "%d customized folder",
            "%d customized folders",
            summary.folders,
        ),
        count_text("%d named style", "%d named styles", summary.styles),
        count_text(
            "%d recent or favorite pictogram",
            "%d recent or favorite pictograms",
            summary.pictograms,
        ),
    ]
}

pub fn restore_report_lines(report: &RestoreReport) -> Vec<String> {
    let [restored, missing, kept] = [&report.restored, &report.missing, &report.kept].map(Vec::len);
    let failed = report.failed.as_slice().len();
    let (added, rejected) = (report.styles_added, report.styles_rejected);
    filled([
        (
            restored,
            count_text("%d icon restored", "%d icons restored", restored),
        ),
        (
            missing,
            count_text(
                "%d folder not found, ignored",
                "%d folders not found, ignored",
                missing,
            ),
        ),
        (
            kept,
            count_text(
                "%d folder whose icon was changed elsewhere, left as it is",
                "%d folders whose icon was changed elsewhere, left as they are",
                kept,
            ),
        ),
        (
            failed,
            count_text(
                "%d icon could not be restored",
                "%d icons could not be restored",
                failed,
            ),
        ),
        (
            added,
            count_text("%d style added", "%d styles added", added),
        ),
        (
            rejected,
            count_text(
                "%d style ignored because it is not valid",
                "%d styles ignored because they are not valid",
                rejected,
            ),
        ),
    ])
}

pub fn report_lines(report: &RegenerationReport) -> Vec<String> {
    let skipped = |wanted: Status| {
        let statuses = report.skipped.iter().map(|(_, status)| *status);
        statuses.filter(|status| *status == wanted).count()
    };
    let (updated, unchanged) = (report.updated.len(), report.unchanged.len());
    let changed = skipped(Status::IconChanged);
    let missing = skipped(Status::FolderMissing);
    let failed = report.failed.as_slice().len();
    filled([
        (
            updated,
            count_text("%d icon updated", "%d icons updated", updated),
        ),
        (
            unchanged,
            count_text(
                "%d icon already up to date",
                "%d icons already up to date",
                unchanged,
            ),
        ),
        (
            changed,
            count_text(
                "%d folder skipped: icon changed outside Custicon",
                "%d folders skipped: icon changed outside Custicon",
                changed,
            ),
        ),
        (
            missing,
            count_text("%d folder not found", "%d folders not found", missing),
        ),
        (
            failed,
            count_text(
                "%d folder could not be updated",
                "%d folders could not be updated",
                failed,
            ),
        ),
    ])
}

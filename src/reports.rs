use std::fmt::Display;

use crate::registry::Entry;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Failures(Vec<(String, String)>);

impl Failures {
    pub fn record(&mut self, folder: String, error: impl Display) {
        let message = error.to_string();
        match self.0.iter_mut().find(|(present, _)| *present == folder) {
            Some((_, present)) => *present = message,
            None => self.0.push((folder, message)),
        }
    }

    pub fn as_slice(&self) -> &[(String, String)] {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    FolderMissing,
    IconChanged,
    IconFileMissing,
    Unreadable,
}

impl Status {
    pub fn repair(self) -> Option<Repair> {
        match self {
            Self::IconFileMissing => Some(Repair::Regenerate),
            Self::IconChanged => Some(Repair::TakeBack),
            Self::FolderMissing => Some(Repair::Forget),
            Self::Ok | Self::Unreadable => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repair {
    Regenerate,
    TakeBack,
    Forget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    Restored,
    KeptUserIcon,
    FolderMissing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Customized {
    pub entry: Entry,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub entry: Entry,
    pub glyph: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub folder: String,
    pub status: Status,
    pub action: Repair,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApplyReport {
    pub applied: Vec<String>,
    pub failed: Failures,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResetReport {
    pub restored: Vec<String>,
    pub kept: Vec<String>,
    pub missing: Vec<String>,
    pub failed: Failures,
}

impl ResetReport {
    pub fn record(&mut self, folder: String, outcome: Reset) {
        match outcome {
            Reset::Restored => self.restored.push(folder),
            Reset::KeptUserIcon => self.kept.push(folder),
            Reset::FolderMissing => self.missing.push(folder),
            Reset::Unknown => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegenerationReport {
    pub updated: Vec<String>,
    pub unchanged: Vec<String>,
    pub skipped: Vec<(String, Status)>,
    pub failed: Failures,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepairReport {
    pub regenerated: Vec<String>,
    pub taken_back: Vec<String>,
    pub forgotten: Vec<String>,
    pub skipped: Vec<String>,
    pub failed: Failures,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupSummary {
    pub folders: usize,
    pub styles: usize,
    pub pictograms: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RestoreReport {
    pub restored: Vec<String>,
    pub kept: Vec<String>,
    pub missing: Vec<String>,
    pub failed: Failures,
    pub styles_added: usize,
    pub styles_rejected: usize,
}

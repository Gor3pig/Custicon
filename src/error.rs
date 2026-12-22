use std::fmt;

use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CusticonError {
    #[error("{0}")]
    IconNotFound(String),
    #[error("{0}")]
    InvalidIcon(String),
    #[error("{0}")]
    InvalidSettings(String),
    #[error("{0}")]
    Folder(String),
    #[error("{0}")]
    Metadata(String),
    #[error("{0}")]
    Store(String),
    #[error("{0}")]
    IconSet(String),
}

pub type Result<T> = std::result::Result<T, CusticonError>;

impl CusticonError {
    pub fn invalid_icon(message: impl fmt::Display) -> Self {
        Self::InvalidIcon(message.to_string())
    }

    pub fn store(message: impl fmt::Display) -> Self {
        Self::Store(message.to_string())
    }

    pub fn icon_set(message: impl fmt::Display) -> Self {
        Self::IconSet(message.to_string())
    }

    pub fn metadata(message: impl fmt::Display) -> Self {
        Self::Metadata(message.to_string())
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::IconNotFound(_) => "IconNotFoundError",
            Self::InvalidIcon(_) => "InvalidIconError",
            Self::InvalidSettings(_) => "InvalidSettingsError",
            Self::Folder(_) => "FolderError",
            Self::Metadata(_) => "MetadataError",
            Self::Store(_) => "StoreError",
            Self::IconSet(_) => "IconSetError",
        }
    }
}

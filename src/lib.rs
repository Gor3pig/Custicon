#![deny(unsafe_code)]

pub mod aboutinfo;
pub mod app;
pub mod atomic;
pub mod backup;
#[cfg(feature = "capture")]
pub mod capture;
pub mod color;
pub mod compose;
pub mod config;
pub mod css;
pub mod customsets;
pub mod dotdirectory;
pub mod environment;
pub mod error;
pub mod folders;
pub mod i18n;
pub mod iconsets;
pub mod inifile;
pub mod input;
pub mod keywords;
pub mod layout;
pub mod library;
pub mod metadata;
pub mod numfmt;
pub mod portal;
pub mod preferences;
pub mod registry;
pub mod render;
pub mod reports;
pub mod service;
pub mod settings;
pub mod store;
pub mod suggestions;
pub mod textglyph;
pub mod textutil;
pub mod themes;
pub mod ui;
pub mod uri;
pub mod xmldecl;
pub mod xmllimits;
pub mod xmltree;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

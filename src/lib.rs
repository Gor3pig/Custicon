#![forbid(unsafe_code)]

pub mod color;
pub mod compose;
pub mod css;
pub mod error;
pub mod input;
pub mod layout;
pub mod numfmt;
pub mod render;
pub mod xmldecl;
pub mod xmltree;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

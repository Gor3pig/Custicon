use std::path::Path;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::error::Result;
use crate::render::{Raster, raster_from_bytes, raster_from_file};

fn texture(raster: Raster) -> gdk::Texture {
    let side = i32::try_from(raster.size()).unwrap_or(i32::MAX);
    let stride = raster.stride();
    gdk::MemoryTexture::new(
        side,
        side,
        gdk::MemoryFormat::B8g8r8a8Premultiplied,
        &glib::Bytes::from_owned(raster.into_data()),
        stride,
    )
    .upcast()
}

pub fn texture_from_bytes(data: &[u8], size: u16) -> Result<gdk::Texture> {
    raster_from_bytes(data, size).map(texture)
}

pub fn texture_from_file(path: &Path, size: u16) -> Result<gdk::Texture> {
    raster_from_file(path, size).map(texture)
}

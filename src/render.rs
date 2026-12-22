use std::io::Cursor;
use std::path::Path;

use cairo::{Context, Filter, Format, ImageSurface, Rectangle};
use gio::glib::Bytes;
use rsvg::{CairoRenderer, Loader};

use crate::color::{Rgb, darker_shade, format_hex};
use crate::error::{CusticonError, Result};
use crate::input::{check_svg_bytes, is_png, png_size, read_icon_bytes};
use crate::layout::{FACE_X, FACE_Y, MIN_VISIBLE_ALPHA, SAMPLE_RADIUS, SAMPLE_SIZE};

const DOTS_PER_INCH: f64 = 90.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    size: usize,
    stride: usize,
    data: Vec<u8>,
}

impl Raster {
    fn from_surface(mut surface: ImageSurface, size: usize) -> Result<Self> {
        surface.flush();
        let stride = usize::try_from(surface.stride()).map_err(CusticonError::invalid_icon)?;
        let data = surface
            .data()
            .map_err(CusticonError::invalid_icon)?
            .to_vec();
        Ok(Self { size, stride, data })
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn stride(&self) -> usize {
        self.stride
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn into_data(self) -> Vec<u8> {
        self.data
    }

    pub fn pixel(&self, x: usize, y: usize) -> (f64, f64, f64, f64) {
        let start = y * self.stride + x * 4;
        let Some(&[blue, green, red, opacity]) = self.data.get(start..start + 4) else {
            return (0.0, 0.0, 0.0, 0.0);
        };
        if x >= self.size || opacity == 0 {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let alpha = f64::from(opacity) / 255.0;
        let channel = |value: u8| (f64::from(value) / 255.0 / alpha).min(1.0);
        (channel(red), channel(green), channel(blue), alpha)
    }
}

fn new_surface(size: u16) -> Result<ImageSurface> {
    if size == 0 {
        return Err(CusticonError::invalid_icon("empty image size"));
    }
    ImageSurface::create(Format::ARgb32, i32::from(size), i32::from(size))
        .map_err(CusticonError::invalid_icon)
}

pub fn raster_from_svg(data: &[u8], size: u16) -> Result<Raster> {
    check_svg_bytes(data)?;
    let stream = gio::MemoryInputStream::from_bytes(&Bytes::from(data));
    let handle = Loader::new()
        .read_stream(&stream, None::<&gio::File>, None::<&gio::Cancellable>)
        .map_err(CusticonError::invalid_icon)?;
    let surface = new_surface(size)?;
    let context = Context::new(&surface).map_err(CusticonError::invalid_icon)?;
    let side = f64::from(size);
    CairoRenderer::new(&handle)
        .with_dpi(DOTS_PER_INCH, DOTS_PER_INCH)
        .render_document(&context, &Rectangle::new(0.0, 0.0, side, side))
        .map_err(CusticonError::invalid_icon)?;
    drop(context);
    Raster::from_surface(surface, usize::from(size))
}

pub fn raster_from_png(data: &[u8], size: u16) -> Result<Raster> {
    png_size(data)?;
    let source = ImageSurface::create_from_png(&mut Cursor::new(data))
        .map_err(CusticonError::invalid_icon)?;
    let surface = new_surface(size)?;
    paint_scaled(&source, &surface, f64::from(size)).map_err(CusticonError::invalid_icon)?;
    Raster::from_surface(surface, usize::from(size))
}

fn paint_scaled(
    source: &ImageSurface,
    target: &ImageSurface,
    side: f64,
) -> std::result::Result<(), cairo::Error> {
    let context = Context::new(target)?;
    context.scale(
        side / f64::from(source.width()),
        side / f64::from(source.height()),
    );
    context.set_source_surface(source, 0.0, 0.0)?;
    context.source().set_filter(Filter::Best);
    context.paint()
}

pub fn raster_from_bytes(data: &[u8], size: u16) -> Result<Raster> {
    if is_png(data) {
        raster_from_png(data, size)
    } else {
        raster_from_svg(data, size)
    }
}

pub fn raster_from_file(path: &Path, size: u16) -> Result<Raster> {
    raster_from_bytes(&read_icon_bytes(path)?, size)
}

fn average_visible(
    raster: &Raster,
    columns: std::ops::Range<usize>,
    rows: std::ops::Range<usize>,
) -> Option<Rgb> {
    let mut total = (0.0, 0.0, 0.0);
    let mut weight = 0.0;
    for y in rows {
        for x in columns.clone() {
            let (red, green, blue, alpha) = raster.pixel(x, y);
            if alpha >= MIN_VISIBLE_ALPHA {
                total.0 += red * alpha;
                total.1 += green * alpha;
                total.2 += blue * alpha;
                weight += alpha;
            }
        }
    }
    (weight > 0.0).then(|| (total.0 / weight, total.1 / weight, total.2 / weight))
}

fn sample_range(position: f64) -> std::ops::Range<usize> {
    let center = (position * f64::from(SAMPLE_SIZE)).round_ties_even() as usize;
    center.saturating_sub(SAMPLE_RADIUS)..center + SAMPLE_RADIUS + 1
}

pub fn face_color(folder_data: &[u8], name: &str) -> Result<Rgb> {
    let raster = raster_from_bytes(folder_data, SAMPLE_SIZE)?;
    let whole = 0..raster.size();
    average_visible(&raster, sample_range(FACE_X), sample_range(FACE_Y))
        .or_else(|| average_visible(&raster, whole.clone(), whole))
        .ok_or_else(|| CusticonError::invalid_icon(format!("{name}: no visible pixel")))
}

pub fn auto_glyph_color(folder_data: &[u8], name: &str) -> Result<String> {
    face_color(folder_data, name).map(|face| format_hex(darker_shade(face)))
}

use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use custicon::compose::{GlyphSource, GlyphStyle, compose, tinted_folder_svg};
use custicon::render::{auto_glyph_color, raster_from_svg};

const FOLDER: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"128\" height=\"128\"><linearGradient id=\"a\"><stop stop-color=\"#62a0ea\"/><stop offset=\"1\" stop-color=\"#afd4ff\"/></linearGradient><path fill=\"#438de6\" d=\"M8 16h40l12 12h60v80H8z\"/><path fill=\"url(#a)\" d=\"M8 40h112v72H8z\"/></svg>";

fn folder_file() -> std::io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("CUSTICON_BENCH_FOLDER") {
        return Ok(PathBuf::from(path));
    }
    let path = std::env::temp_dir().join("custicon-bench-folder.svg");
    std::fs::write(&path, FOLDER)?;
    Ok(path)
}

fn icons(criterion: &mut Criterion) {
    let Ok(folder) = folder_file() else {
        return;
    };
    let Ok(data) = std::fs::read(&folder) else {
        return;
    };
    let glyph = GlyphSource::Path(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/custicon/phosphor/heart.svg"
    )));
    let build = || {
        let color = auto_glyph_color(&data, "folder")?;
        compose(&folder, Some(&glyph), &GlyphStyle::new(&color))
    };
    let tinted = || {
        let base = tinted_folder_svg(&folder, "#e01b24", false)?;
        let mut style = GlyphStyle::new(&auto_glyph_color(&base, "folder")?);
        style.folder_tint = Some("#e01b24".to_owned());
        compose(&folder, Some(&glyph), &style)
    };
    let style = GlyphStyle::new("#241f31");
    criterion.bench_function("build", |b| b.iter(|| black_box(build())));
    criterion.bench_function("build_tinted", |b| b.iter(|| black_box(tinted())));
    criterion.bench_function("compose", |b| {
        b.iter(|| black_box(compose(&folder, Some(&glyph), &style)));
    });
    let svg = build().unwrap_or_default();
    for size in [64, 256] {
        criterion.bench_function(&format!("render_{size}"), |b| {
            b.iter(|| black_box(raster_from_svg(svg.as_bytes(), size)));
        });
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default().warm_up_time(Duration::from_millis(500)).measurement_time(Duration::from_secs(2));
    targets = icons
}
criterion_main!(benches);

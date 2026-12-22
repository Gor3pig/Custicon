mod support;

use std::path::Path;
use std::process::Command;

use cairo::{Format, ImageSurface};
use custicon::error::CusticonError;
use custicon::input::read_icon_bytes;
use custicon::layout::MAX_FILE_BYTES;
use custicon::render::{face_color, raster_from_bytes, raster_from_file, raster_from_svg};
use support::TestResult;

const HALF: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><rect width=\"8\" height=\"8\" fill=\"#f00\" fill-opacity=\"0.5\"/></svg>";

fn blank_png(width: i32, height: i32) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut data = Vec::new();
    ImageSurface::create(Format::ARgb32, width, height)?.write_to_png(&mut data)?;
    Ok(data)
}

fn message<T>(result: Result<T, CusticonError>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

#[test]
fn an_empty_size_is_refused_and_one_pixel_is_drawn() -> TestResult {
    assert_eq!(message(raster_from_svg(HALF, 0)), "empty image size");
    assert_eq!(raster_from_svg(HALF, 1)?.data().len(), 4);
    Ok(())
}

#[test]
fn pixels_are_not_premultiplied_and_stop_at_the_edges() -> TestResult {
    let raster = raster_from_svg(HALF, 8)?;
    let (red, green, blue, alpha) = raster.pixel(4, 4);
    assert!((red - 1.0).abs() < 0.01 && (alpha - 0.5).abs() < 0.01);
    assert_eq!((green, blue), (0.0, 0.0));
    assert_eq!(raster.pixel(8, 0), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(raster.pixel(0, 8), (0.0, 0.0, 0.0, 0.0));
    Ok(())
}

#[test]
fn a_png_beyond_the_side_limit_is_refused_before_decoding() -> TestResult {
    assert!(raster_from_bytes(&blank_png(4096, 1)?, 8).is_ok());
    assert_eq!(
        message(raster_from_bytes(&blank_png(4097, 1)?, 8)),
        "PNG too large"
    );
    Ok(())
}

#[test]
fn an_invisible_folder_has_no_color() -> TestResult {
    let error = message(face_color(&blank_png(16, 16)?, "folder.png"));
    assert_eq!(error, "folder.png: no visible pixel");
    Ok(())
}

#[test]
fn special_and_missing_files_are_refused_without_blocking() -> TestResult {
    let scratch = std::env::temp_dir().join(format!("custicon-files-{}", std::process::id()));
    std::fs::create_dir_all(&scratch)?;
    let pipe = scratch.join("pipe.svg");
    assert!(Command::new("mkfifo").arg(&pipe).status()?.success());
    let large = scratch.join("large.svg");
    std::fs::File::create(&large)?.set_len(MAX_FILE_BYTES + 1)?;
    let limit = scratch.join("limit.svg");
    std::fs::File::create(&limit)?.set_len(MAX_FILE_BYTES)?;
    assert_eq!(
        message(read_icon_bytes(&pipe)),
        "pipe.svg: not a regular file"
    );
    assert_eq!(
        message(read_icon_bytes(&large)),
        "large.svg: file too large"
    );
    assert_eq!(read_icon_bytes(&limit)?.len() as u64, MAX_FILE_BYTES);
    assert_eq!(
        message(read_icon_bytes(Path::new("/dev/zero"))),
        "zero: not a regular file"
    );
    assert!(message(read_icon_bytes(&scratch)).ends_with("not a regular file"));
    let missing = message(raster_from_file(&scratch.join("absent é.svg"), 8));
    assert!(
        missing.starts_with("absent é.svg: ") && !missing.contains("os error"),
        "{missing}"
    );
    std::fs::remove_dir_all(&scratch)?;
    Ok(())
}

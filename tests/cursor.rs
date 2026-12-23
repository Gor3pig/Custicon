mod support;

use std::fs;

use custicon::ui::cursor::{CursorImage, cursor_image, hand_image};
use support::{Scratch, TestResult};

const IMAGE_KIND: u32 = 0xfffd_0002;

fn words(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn cursor_file(images: &[(u32, [u32; 4], u8)]) -> Vec<u8> {
    let count = images.len() as u32 + 1;
    let mut data = [b"Xcur".to_vec(), words(&[16, 0x10000, count])].concat();
    let mut start = 16 + 12 * count;
    data.extend(words(&[0xfffe_0001, 1, start]));
    let mut chunks = Vec::new();
    for (size, [width, height, hot_x, hot_y], color) in images {
        data.extend(words(&[IMAGE_KIND, *size, start]));
        let length = width.saturating_mul(*height).saturating_mul(4).min(1 << 16);
        chunks.extend(words(&[
            36, IMAGE_KIND, *size, 1, *width, *height, *hot_x, *hot_y, 50,
        ]));
        chunks.extend(vec![*color; length as usize]);
        start += 36 + length;
    }
    [data, chunks].concat()
}

fn image([width, height, hot_x, hot_y]: [u32; 4], color: u8) -> CursorImage {
    CursorImage {
        width,
        height,
        hot_x,
        hot_y,
        pixels: vec![color; (width * height * 4) as usize],
    }
}

#[test]
fn the_nearest_size_is_read() {
    let data = cursor_file(&[
        (24, [3, 2, 1, 1], 7),
        (24, [3, 2, 0, 0], 8),
        (48, [6, 4, 2, 2], 9),
    ]);
    let small = Some(image([3, 2, 1, 1], 7));
    let large = Some(image([6, 4, 2, 2], 9));
    assert_eq!(cursor_image(&data, 24), small);
    assert_eq!(cursor_image(&data, 1), small);
    assert_eq!(cursor_image(&data, 48), large);
    assert_eq!(cursor_image(&data, 500), large);
}

#[test]
fn damaged_cursors_are_refused() {
    let good = cursor_file(&[(24, [3, 2, 3, 2], 7)]);
    assert!(cursor_image(&good, 24).is_some());
    for length in 0..good.len() {
        assert_eq!(cursor_image(&good[..length], 24), None, "{length} bytes");
    }
    for area in [
        [0, 2, 0, 0],
        [3, 0, 0, 0],
        [513, 1, 0, 0],
        [1, 513, 0, 0],
        [u32::MAX, u32::MAX, 0, 0],
        [3, 2, 4, 0],
        [3, 2, 0, 3],
    ] {
        assert_eq!(
            cursor_image(&cursor_file(&[(24, area, 7)]), 24),
            None,
            "{area:?}"
        );
    }
    let mut other_kind = good.clone();
    other_kind[44..48].copy_from_slice(&0xfffe_0001_u32.to_le_bytes());
    assert_eq!(cursor_image(&other_kind, 24), None);
    for position in (0..good.len().min(76)).step_by(4) {
        let mut data = good.clone();
        data[position..position + 4].copy_from_slice(&[0xff; 4]);
        let _ = cursor_image(&data, 24);
    }
}

#[test]
fn the_hand_comes_from_the_theme_or_the_default_one() -> TestResult {
    let scratch = Scratch::new("cursors")?;
    let dirs = [scratch.path().join("user"), scratch.path().join("system")];
    let write = |place: &str, color: u8| -> std::io::Result<()> {
        let file = scratch.path().join(place);
        fs::create_dir_all(file.parent().unwrap_or(scratch.path()))?;
        fs::write(file, cursor_file(&[(24, [2, 2, 1, 1], color)]))
    };
    let color =
        |theme: &str| hand_image(&dirs, theme, 24).and_then(|image| image.pixels.first().copied());
    assert_eq!(color("Mine"), None);
    write("system/Adwaita/cursors/grabbing", 1)?;
    assert_eq!(color("Mine"), Some(1));
    write("system/Mine/cursors/closedhand", 2)?;
    assert_eq!(color("Mine"), Some(2));
    write("user/Mine/cursors/grabbing", 3)?;
    assert_eq!(color("Mine"), Some(3));
    fs::write(scratch.path().join("user/Mine/cursors/grabbing"), "damaged")?;
    assert_eq!(color("Mine"), Some(2));
    write("other/cursors/grabbing", 4)?;
    assert_eq!(color("../other"), Some(1));
    Ok(())
}

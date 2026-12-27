//! A process that reads pictures gives the same as reading them here, and one that has gone is
//! replaced. Alone in its file, as it ends processes that other tests would be using.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::process::Command;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use nexmap_picture::{MAX_PIXELS, Picture, Pixels, Use, look, process, read, to_draw, to_fit};

/// The processes that this one has started and that still run.
fn running() -> Vec<String> {
    let mine = format!("\nPPid:\t{}\n", std::process::id());
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let ids = all.filter_map(|entry| entry.file_name().into_string().ok());
    ids.filter(|id| {
        let status = std::fs::read_to_string(format!("/proc/{id}/status")).unwrap_or_default();
        status.contains(&mine) && !status.contains("State:\tZ")
    })
    .collect()
}

#[test]
fn a_process_gives_the_same_pixels_and_is_replaced_when_it_has_gone() {
    let drawing = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200">
        <defs><linearGradient id="g"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs>
        <path d="M3.3 9L391 60L200 190z" fill="url(#g)" opacity=".7" stroke="black" stroke-width=".4"/>
        <text x="20" y="150" font-size="40">Plan</text></svg>"##
        .as_bytes()
        .to_vec();
    let photo = RgbaImage::from_fn(1700, 900, |x, y| {
        Rgba([(x * y) as u8, x as u8, (y ^ x) as u8, 255 - (y % 9) as u8])
    });
    let photo = DynamicImage::ImageRgba8(photo);
    let packed = |format| {
        let mut out = std::io::Cursor::new(Vec::new());
        let plain = DynamicImage::ImageRgb8(photo.to_rgb8());
        if format == ImageFormat::Jpeg { &plain } else { &photo }.write_to(&mut out, format).unwrap();
        out.into_inner()
    };
    let files = [drawing, packed(ImageFormat::Png), packed(ImageFormat::Jpeg), packed(ImageFormat::WebP)];
    let all = || -> Vec<(Picture, bool, Vec<Pixels>)> {
        let each = |bytes: &Vec<u8>| {
            let print = Use::Print { width: 610.5, height: 305.2 };
            let mut pixels = vec![
                to_draw(bytes, Use::Screen, MAX_PIXELS).unwrap(),
                to_draw(bytes, Use::Screen, 300_000).unwrap(),
                to_draw(bytes, print, MAX_PIXELS).unwrap(),
            ];
            // Four times over, as in the largest export.
            pixels.extend(to_fit(bytes, [0.3, 0.6, 3200.4, 1600.2], MAX_PIXELS));
            (read(bytes).unwrap(), look(bytes).unwrap(), pixels)
        };
        files.iter().map(each).collect()
    };
    let here = all();
    assert_eq!((here[0].2.len(), here[1].2[0].width), (4, 1700));
    assert!(running().is_empty(), "nothing has been started yet");

    process::use_program(env!("CARGO_BIN_EXE_read-pictures").into());
    assert!(all() == here, "the same, to the last pixel");
    let first = running();
    assert_eq!(first.len(), 1, "one does it all");
    for _ in 0..3 {
        let before = running();
        assert!(Command::new("kill").arg(&before[0]).status().unwrap().success());
        assert_eq!(look(&files[0]), Ok(false));
        let now = running();
        assert!(now.len() == 1 && now != before, "{before:?} {now:?}");
    }
}

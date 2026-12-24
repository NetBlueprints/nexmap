//! Pictures from strangers: made to give something away, or to never end.
#![allow(clippy::unwrap_used)]
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, RgbImage};
use nexmap_picture::{PictureError, read, to_draw};

fn svg(inner: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="200">{inner}</svg>"#
    )
}
fn inside(href: &str) -> Vec<u8> {
    STANDARD.decode(href.split_once(";base64,").unwrap().1).unwrap()
}

fn photo() -> Vec<u8> {
    let mut jpg = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::new(20, 20)).write_to(&mut jpg, ImageFormat::Jpeg).unwrap();
    let jpg = jpg.into_inner();
    let note = b"Exif\0\0GPS 51.5N 0.12W HOME-OF-KESTREL";
    let mut out = jpg[..2].to_vec();
    out.extend([0xff, 0xe1]);
    out.extend(((note.len() + 2) as u16).to_be_bytes());
    out.extend(note);
    out.extend(&jpg[2..]);
    out
}

#[test]
fn a_photograph_on_its_own_loses_its_place() {
    let read = read(&photo()).unwrap();
    assert!(!inside(&read.href).windows(15).any(|w| w == b"HOME-OF-KESTREL"));
}

#[test]
fn a_photograph_inside_an_svg_loses_its_place_too() {
    let text = svg(&format!(
        r#"<image width="20" height="20" xlink:href="data:image/jpeg;base64,{}"/>"#,
        STANDARD.encode(photo())
    ));
    let read = read(text.as_bytes()).unwrap();
    let out = String::from_utf8(inside(&read.href)).unwrap();
    let kept = out
        .split("base64,")
        .nth(1)
        .map(|t| {
            STANDARD.decode(t.split('"').next().unwrap().split_whitespace().collect::<String>()).unwrap()
        })
        .unwrap_or_default();
    assert!(!kept.is_empty(), "the picture itself is there");
    assert!(!kept.windows(15).any(|w| w == b"HOME-OF-KESTREL"), "where it was taken is still in it");
}

/// A PNG of nothing, `side` pixels each way, a few kilobytes long.
fn vast(side: u32) -> Vec<u8> {
    use std::io::Write;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        png.extend((data.len() as u32).to_be_bytes());
        let mut c = flate2::Crc::new();
        c.update(kind);
        c.update(data);
        png.extend(kind);
        png.extend(data);
        png.extend(c.sum().to_be_bytes());
    };
    let mut head = side.to_be_bytes().to_vec();
    head.extend(side.to_be_bytes());
    head.extend([1, 0, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let row = vec![0u8; side as usize / 8 + 1];
    for _ in 0..side {
        z.write_all(&row).unwrap();
    }
    chunk(b"IDAT", &z.finish().unwrap());
    chunk(b"IEND", &[]);
    png
}

#[test]
fn a_picture_too_large_on_its_own_is_too_large_inside_an_svg() {
    let png = vast(30_000);
    assert!(read(&png).is_err(), "refused on its own");
    let text = svg(&format!(
        r#"<image width="20" height="20" xlink:href="data:image/png;base64,{}"/>"#,
        STANDARD.encode(&png)
    ));
    assert!(matches!(read(text.as_bytes()), Err(PictureError::TooLarge { .. })));
    // One in a design from another program is not drawn either.
    assert!(to_draw(&png).is_none() && to_draw(text.as_bytes()).is_none());
}

#[test]
fn a_drawing_made_to_never_end_is_refused_quickly() {
    let effect = r#"<defs><filter id="f"><feTurbulence numOctaves="9" baseFrequency=".9"/><feGaussianBlur stdDeviation="9"/></filter></defs>"#;
    let one = r##"<rect width="400" height="200" filter="url(#f)"/>"##;
    let many = svg(&format!("{effect}{}", one.repeat(300)));
    let began = std::time::Instant::now();
    for text in [
        svg(&format!(
            r#"<image width="9" height="9" xlink:href="data:image/svg+xml;base64,{}"/>"#,
            STANDARD.encode(&many)
        )),
        many,
        svg(&r#"<g opacity=".5"><rect width="400" height="200"/><rect width="4" height="2"/></g>"#
            .repeat(20_000)),
        svg(&format!(r#"<defs><filter id="f"><feMorphology radius="90"/></filter></defs>{one}"#)),
    ] {
        assert_eq!(read(text.as_bytes()).map(|p| p.notes), Err(PictureError::TooSlow));
    }
    assert!(began.elapsed().as_secs() < 30);
}

#[test]
fn an_ordinary_drawing_with_shadows_and_much_detail_is_fine() {
    let shadow = r#"<defs><filter id="s"><feDropShadow dx="1" dy="1" stdDeviation="2"/></filter></defs>"#;
    let room = r##"<rect x="20" y="20" width="60" height="40" fill="white" filter="url(#s)"/>"##;
    let wall = r#"<path d="M10 10L60 40" stroke="black"/>"#;
    assert!(read(svg(&format!("{shadow}{}{}", room.repeat(60), wall.repeat(20_000))).as_bytes()).is_ok());
}

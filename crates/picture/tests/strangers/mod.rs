//! Pictures from strangers: made to give something away, or to never end. The same is tried in
//! this process and in one that is there for it.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, RgbImage};
use nexmap_picture::{MAX_PIXELS, Picture, PictureError, Pixels, Room, Use};

pub fn read(bytes: &[u8]) -> Result<Picture, PictureError> {
    crate::begin();
    nexmap_picture::read(bytes)
}

pub fn look(bytes: &[u8]) -> Result<bool, PictureError> {
    crate::begin();
    nexmap_picture::look(bytes)
}

pub fn to_draw(bytes: &[u8], wanted: Use, most: u64) -> Result<Pixels, PictureError> {
    crate::begin();
    nexmap_picture::to_draw(bytes, wanted, most)
}

pub fn svg(inner: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="200">{inner}</svg>"#
    )
}
fn inside(href: &str) -> Vec<u8> {
    STANDARD.decode(href.split_once(";base64,").unwrap().1).unwrap()
}

fn shown(bytes: &[u8]) -> Result<Pixels, PictureError> {
    to_draw(bytes, Use::Screen, MAX_PIXELS)
}

pub fn sample(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/pictures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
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
pub fn vast(side: u32) -> Vec<u8> {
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
    assert!(shown(&png).is_err() && shown(text.as_bytes()).is_err());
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

#[test]
fn small_files_that_ask_for_very_much_are_refused_at_once() {
    let began = std::time::Instant::now();
    for (name, why) in [
        ("far-corner.svg", PictureError::TooFar),
        ("long-arc.svg", PictureError::TooFar),
        ("flat-arc.svg", PictureError::TooFar),
        ("large-tile.svg", PictureError::TooSlow),
        ("first-frame.gif", PictureError::Damaged),
    ] {
        let bytes = sample(name);
        for refused in [read(&bytes).map(drop), shown(&bytes).map(drop), look(&bytes).map(drop)] {
            assert_eq!(refused, Err(why.clone()), "{name}");
        }
    }
    // Its first frame is as it should be, and nothing else is looked at.
    let second = sample("second-frame.gif");
    assert!(read(&second).unwrap().notes[0].contains("moves"));
    assert_eq!(shown(&second).map(|p| (p.width, p.height)), Ok((9, 9)));
    assert_eq!(look(&second), Ok(true));
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}

#[test]
fn an_arc_within_reach_that_is_cut_very_often_is_refused() {
    let one = "M0 0A.0000001 99 0 0 0 99 0";
    let text = svg(&format!(r#"<path d="{}"/>"#, one.repeat(60_000)));
    assert_eq!(read(text.as_bytes()), Err(PictureError::TooSlow));
}

#[test]
fn a_part_used_again_and_again_is_refused_before_it_is_written_out() {
    let corners = "M0 0".to_owned() + &"L1 2".repeat(5_000);
    let mut twice = format!(r#"<g id="a0"><path d="{corners}"/></g>"#);
    for n in 1..12 {
        let last = n - 1;
        twice += &format!(r##"<g id="a{n}"><use xlink:href="#a{last}"/><use xlink:href="#a{last}"/></g>"##);
    }
    let marker = format!(r#"<marker id="m" markerWidth="4" markerHeight="4"><path d="{corners}"/></marker>"#);
    let pattern = format!(r#"<pattern id="p" width="1" height="1"><path d="{corners}"/></pattern>"#);
    let shapes = r#"<rect width="9" height="9"/>"#.repeat(2_000);
    let deep: String =
        (0..5_000).map(|n| format!(r##"<g id="b{n}"><use xlink:href="#b{}"/></g>"##, n + 1)).collect();
    for (text, why) in [
        (twice, PictureError::TooSlow),
        (format!(r#"{marker}<g marker-mid="url(#m)"><path d="{corners}"/></g>"#), PictureError::TooSlow),
        (format!(r#"{pattern}<g fill="url(#p)">{shapes}</g>"#), PictureError::TooSlow),
        (format!(r#"{pattern}<style>rect{{fill:url( '#p' )}}</style>{shapes}"#), PictureError::TooSlow),
        (deep, PictureError::TooDeep),
    ] {
        assert_eq!(read(svg(&text).as_bytes()), Err(why), "{}", &text[..60]);
    }
}

#[test]
fn many_layers_or_dashes_do_not_fill_the_memory() {
    let nested = |n: usize| {
        svg(&format!(
            "{}{}{}",
            r#"<g opacity=".9">"#.repeat(n),
            r#"<rect width="400" height="200"/>"#,
            "</g>".repeat(n)
        ))
    };
    let (few, many) = (shown(nested(1).as_bytes()).unwrap(), shown(nested(60).as_bytes()).unwrap());
    assert_eq!((few.width, few.height), (2048, 1024));
    assert!(many.width > 500 && many.count() * 60 < 210_000_000, "{}", many.width);
    let dashes = r#"<path d="M0 0H900000" stroke="red" stroke-dasharray=".5 .5"/>"#.repeat(200);
    let handed =
        r#"<g style="stroke-dasharray:.5" stroke="red"><path d="M0 0C9000000 0 0 9000000 1 1"/></g>"#;
    for text in [
        dashes,
        format!("<style>path{{stroke-dasharray:.1 .1}}</style>{}", r#"<path d="M0 0H90000"/>"#.repeat(20)),
        handed.repeat(2),
    ] {
        assert_eq!(read(svg(&text).as_bytes()), Err(PictureError::TooSlow), "{}", &text[..60]);
    }
}

#[test]
fn ordinary_arrows_hatching_and_symbols_are_fine() {
    let many: String = (0..3_000)
        .map(|n| {
            let (x, y) = (n % 60 * 6, n / 60 * 4);
            format!(r##"<path d="M{x} {y}h4v2" class="wall"/><use xlink:href="#door" x="{x}" y="{y}"/>"##)
        })
        .collect();
    let text = svg(&format!(
        r##"<defs><marker id="end" markerWidth="4" markerHeight="4"><path d="M0 0L4 2L0 4z"/></marker>
        <pattern id="hatch" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 4L4 0" stroke="black"/></pattern>
        <symbol id="door"><path d="M0 0A2 2 0 0 1 2 2" fill="none" stroke="black"/></symbol></defs>
        <style>.wall{{fill:none;stroke:#000;marker-end:url(#end)}}</style>
        <rect width="400" height="200" fill="url(#hatch)"/>{many}"##
    ));
    assert!(read(text.as_bytes()).is_ok());
    let pixels = shown(text.as_bytes()).unwrap();
    assert!(pixels.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255 && p[0] < 40));
}

#[test]
fn what_is_shown_is_pixels_of_the_size_that_is_wanted() {
    let drawing = svg(r#"<rect width="400" height="200" fill="red" fill-opacity=".5"/>"#);
    let print = to_draw(drawing.as_bytes(), Use::Print { width: 300., height: 150. }, MAX_PIXELS).unwrap();
    assert_eq!((print.width, print.height, &print.rgba[..4]), (600, 300, &[255, 0, 0, 128][..]));
    let small = to_draw(drawing.as_bytes(), Use::Screen, 5_000).unwrap();
    assert!(small.count() <= 5_100 && small.width == small.height * 2);
    let photograph = vast(3_000);
    assert_eq!(shown(&photograph).map(|p| p.width), Ok(3_000));
    assert_eq!(to_draw(&photograph, Use::Screen, 1_000_000).map(|p| p.width), Ok(1_000));
    assert_eq!(to_draw(&photograph, Use::Screen, 0), Err(PictureError::NoRoom));
    assert!(image::guess_format(&print.to_png().unwrap()).is_ok());
}

#[test]
fn many_large_pictures_share_the_room_there_is() {
    let mut room = Room::default();
    let sizes: Vec<u64> = (0..100)
        .map(|_| {
            let pixels = room.share().min(16_000_000);
            room.take(pixels);
            pixels
        })
        .collect();
    assert_eq!(sizes[..2], [16_000_000; 2]);
    assert!(sizes[11] > 4_000_000 && sizes[40] > 90_000, "{sizes:?}");
    assert!(sizes.iter().sum::<u64>() <= nexmap_picture::MAX_SHOWN && sizes[99] == 0);
}

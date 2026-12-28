//! Pictures from anywhere, through a process of their own as in the app: what is taken,
//! what is refused, and what an attacker gets for his trouble.

#![allow(clippy::unwrap_used)]

use std::{
    io::Cursor,
    sync::Once,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use nexmap_images::{
    Cancel, ImageError, LONGEST, MAX_BYTES, MAX_SIDE, MOST_KEPT, OpenPicture, Picture, Source, take_in,
    to_measure, worker,
};

const LIGHT: &[u8] = include_bytes!("pictures/kestrel-light.svg");
const DARK: &[u8] = include_bytes!("pictures/kestrel-dark.svg");
const PAPER: [u8; 3] = [255; 3];
const NIGHT: [u8; 3] = [15; 3];

fn take(bytes: &[u8]) -> Result<Picture, ImageError> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| worker::use_program(env!("CARGO_BIN_EXE_read-picture").into()));
    take_in(Source::Bytes(bytes.to_vec()), &Cancel::default())
}

fn open(bytes: &[u8]) -> OpenPicture {
    let made = take(bytes).unwrap();
    OpenPicture::read(&made.id, &made.href).unwrap()
}

fn inside(made: &Picture) -> Vec<u8> {
    STANDARD.decode(made.href.split_once(";base64,").unwrap().1).unwrap()
}

fn packed(picture: &RgbaImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Vec::new();
    let picture = DynamicImage::ImageRgba8(picture.clone());
    let plain = matches!(format, ImageFormat::Jpeg);
    let picture = if plain { picture.into_rgb8().into() } else { picture };
    picture.write_to(&mut Cursor::new(&mut out), format).unwrap();
    out
}

/// A bar of one colour on a ground with room round it.
fn bar(colour: [u8; 4], ground: [u8; 4]) -> RgbaImage {
    RgbaImage::from_fn(600, 300, |x, y| {
        Rgba(if (100..500).contains(&x) && (100..200).contains(&y) { colour } else { ground })
    })
}

/// Something like a photograph: smooth, with a little noise.
fn photo(width: u32, height: u32) -> RgbaImage {
    let mut seed = 7u32;
    RgbaImage::from_fn(width, height, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 28) as f32;
        let wave = |a: f32, b: f32| ((x as f32 / a).sin() * (y as f32 / b).cos() * 90. + 128. + noise) as u8;
        Rgba([wave(170., 90.), wave(60., 210.), wave(330., 40.), 255])
    })
}

fn svg(inside: &str) -> Vec<u8> {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="200">{inside}</svg>"#
    )
    .into_bytes()
}

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 })
    })
}

/// Puts a block into a PNG, after its header.
fn with_block(mut png: Vec<u8>, name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let words = [name, data].concat();
    let mut block = (data.len() as u32).to_be_bytes().to_vec();
    block.extend(&words);
    block.extend(crc(&words).to_be_bytes());
    png.splice(33..33, block);
    png
}

fn with_exif(jpeg: &[u8], exif: &[u8]) -> Vec<u8> {
    let note = [b"Exif\0\0", exif].concat();
    let length = ((note.len() + 2) as u16).to_be_bytes();
    [&jpeg[..2], &[0xff, 0xe1], &length, &note, &jpeg[2..]].concat()
}

/// A PNG whose header says another size.
fn with_size(mut png: Vec<u8>, width: u32, height: u32) -> Vec<u8> {
    png[16..20].copy_from_slice(&width.to_be_bytes());
    png[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc(&png[12..29]).to_be_bytes();
    png[29..33].copy_from_slice(&crc);
    png
}

#[test]
fn every_kind_is_taken_and_its_empty_margins_go() {
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        let made = take(&packed(&bar([20, 40, 90, 255], [0; 4]), format)).unwrap();
        assert_eq!((made.width, made.height, made.notes.len()), (400, 100, 0), "{format:?}");
    }
    // Of a white ground a little stays.
    let made = take(&packed(&bar([20, 40, 90, 255], [255; 4]), ImageFormat::Jpeg)).unwrap();
    assert!((416..=432).contains(&made.width) && (116..=132).contains(&made.height), "{made:?}");
    let made = take(LIGHT).unwrap();
    assert!((2000..=2048).contains(&made.width) && (500..700).contains(&made.height), "{made:?}");
    assert!(made.id.starts_with("sha256-") && made.id.len() == 71);
    assert_eq!(made, take(LIGHT).unwrap(), "the same every time");
    // As many programs write one.
    let named = [
        br#"<?xml version="1.0"?><!-- a mark --><!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#
            .as_slice(),
        LIGHT,
    ]
    .concat();
    assert_eq!(take(&named).unwrap().id, made.id);
}

#[test]
fn a_coloured_or_dark_ground_belongs_to_the_picture() {
    for ground in [[123, 30, 58, 255], [11, 61, 145, 255], [0, 0, 0, 255], [225, 225, 225, 255]] {
        let made = take(&packed(&bar([255; 4], ground), ImageFormat::Png)).unwrap();
        assert_eq!((made.width, made.height), (600, 300), "{ground:?}");
    }
    // The clear room round such a square goes, and nearly white is as good as white.
    let square = RgbaImage::from_fn(500, 500, |x, y| {
        let inside = (100..400).contains(&x) && (100..400).contains(&y);
        Rgba(match inside {
            true if (200..300).contains(&x) => [255; 4],
            true => [123, 30, 58, 255],
            false => [0; 4],
        })
    });
    let made = take(&packed(&square, ImageFormat::Png)).unwrap();
    assert_eq!((made.width, made.height), (300, 300));
    let made = take(&packed(&bar([20, 40, 90, 255], [246, 244, 241, 255]), ImageFormat::Png)).unwrap();
    assert!(made.width < 440, "{}", made.width);
    // One colour and nothing else is nothing to see.
    assert_eq!(
        take(&packed(&bar([9, 90, 9, 255], [9, 90, 9, 255]), ImageFormat::Png)),
        Err(ImageError::Empty)
    );
}

#[test]
fn a_picture_made_to_measure_counts_every_pixel() {
    // Stripes of one pixel: whatever only looks at some of them finds black or nothing.
    let stripes = RgbaImage::from_fn(900, 90, |x, _| Rgba(if x % 2 == 0 { [0, 0, 0, 255] } else { [0; 4] }));
    let href =
        |p: &RgbaImage| format!("data:image/png;base64,{}", STANDARD.encode(packed(p, ImageFormat::Png)));
    let made = to_measure(&href(&stripes), 131, 13).unwrap();
    let bytes = STANDARD.decode(made.split_once(',').unwrap().1).unwrap();
    let made = image::load_from_memory(&bytes).unwrap().into_rgba8();
    assert_eq!(made.dimensions(), (131, 13));
    assert!(made.pixels().all(|p| p.0[3].abs_diff(128) < 20 && p.0[..3] == [0; 3]));
    // No smaller than it is, and nothing that is not one of ours.
    assert!(
        to_measure(&href(&stripes), 900, 90).is_none()
            && to_measure("data:image/png;base64,AAAA", 9, 9).is_none()
    );
    assert!(to_measure(&href(&stripes), 0, 9).is_none());
}

#[test]
fn a_photograph_is_kept_small_and_still_looks_like_itself() {
    let picture = photo(3000, 2000);
    let made = take(&packed(&picture, ImageFormat::Jpeg)).unwrap();
    assert_eq!((made.width, made.height), (LONGEST, 1365));
    assert!(inside(&made).len() <= MOST_KEPT && made.href.starts_with("data:image/webp"));
    let small = OpenPicture::read(&made.id, &made.href).unwrap().small(300, 200);
    let apart: u32 = small
        .enumerate_pixels()
        .map(|(x, y, p)| u32::from(p.0[1].abs_diff(picture.get_pixel(x * 10 + 5, y * 10 + 5).0[1])))
        .sum();
    assert!(apart / (300 * 200) < 12, "{}", apart / (300 * 200));
    // Nothing but noise cannot be packed, so it is made smaller until it can.
    let mut seed = 9u32;
    let noise = RgbaImage::from_fn(1500, 1500, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, _] = seed.to_be_bytes();
        Rgba([r, g, b, 255])
    });
    let made = take(&packed(&noise, ImageFormat::Png)).unwrap();
    assert!(inside(&made).len() <= MOST_KEPT && made.width >= 300, "{}", made.width);
}

#[test]
fn nothing_the_file_said_about_itself_comes_along() {
    let plain = packed(&bar([20, 40, 90, 255], [0; 4]), ImageFormat::Png);
    let made = take(&plain).unwrap();
    let said = with_block(plain.clone(), b"tEXt", b"Comment\0made at home by Robin");
    let behind = [plain.as_slice(), b"PK\x03\x04 <script>alert('Robin')</script>"].concat();
    for file in [said, behind] {
        let again = take(&file).unwrap();
        assert_eq!(again.id, made.id);
        assert!(!inside(&again).windows(5).any(|w| w == b"Robin"));
    }
    // Nor does colour that was cut out and cannot be seen.
    let hidden = take(&packed(&bar([20, 40, 90, 255], [200, 10, 10, 0]), ImageFormat::Png)).unwrap();
    assert_eq!(hidden.id, made.id);
    // Nor where a photograph was taken. Which way up it was is seen to first: 6 is a
    // quarter turn.
    let jpeg = packed(&photo(640, 480), ImageFormat::Jpeg);
    let turned = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0GPS 51.5N HOME-OF-KESTREL";
    let made = take(&with_exif(&jpeg, turned)).unwrap();
    assert_eq!((made.width, made.height), (480, 640));
    assert!(!inside(&made).windows(15).any(|w| w == b"HOME-OF-KESTREL"));
}

/// A bitmap as it is copied: a red bar on white, 24 bits, bottom line first.
fn copied(width: u32, height: u32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    out.extend([0; 12]);
    for n in [40, width, height, 1 | 24 << 16] {
        out.extend(n.to_le_bytes());
    }
    out.resize(14 + 40, 0);
    for line in 0..height {
        for _ in 0..width {
            out.extend(if line < height / 2 { [0, 0, 250] } else { [255; 3] });
        }
        out.resize(14 + 40 + ((width * 3).next_multiple_of(4) * (line + 1)) as usize, 0);
    }
    out
}

#[test]
fn a_bitmap_is_taken_from_the_clipboard_and_not_as_a_file() {
    let bytes = copied(301, 300);
    let made = take(&bytes).unwrap();
    assert!(inside(&made).starts_with(b"\x89PNG") || inside(&made).starts_with(b"RIFF"));
    assert_eq!((made.width, made.height), (301, 300), "{:?}", made.notes);
    // Larger than a file may be, as a copied screen is, but not too many pixels.
    let screen = copied(3840, 2160);
    assert!(screen.len() > 2 * MAX_BYTES);
    assert_eq!(take(&screen).unwrap().width, LONGEST);

    let file = std::env::temp_dir().join(format!("nexmap-{}.bmp", std::process::id()));
    std::fs::write(&file, &bytes).unwrap();
    let as_file = take_in(Source::File(file.clone()), &Cancel::default());
    std::fs::remove_file(file).unwrap();
    assert_eq!(as_file, Err(ImageError::OtherKind("BMP")));
    // Eight bits, missing its end, and too wide by its header.
    let mut few = bytes.clone();
    few[28] = 8;
    assert_eq!(take(&few), Err(ImageError::OtherKind("BMP")));
    assert_eq!(take(&bytes[..9_000]), Err(ImageError::Damaged));
    let wide = copied(MAX_SIDE + 1, 2);
    assert_eq!(take(&wide), Err(ImageError::TooManyPixels { width: MAX_SIDE + 1, height: 2 }));
}

#[test]
fn other_files_are_refused_by_name_and_damaged_ones_in_words() {
    let mut gif = Vec::new();
    DynamicImage::ImageRgba8(bar([9, 9, 9, 255], [255; 4]))
        .write_to(&mut Cursor::new(&mut gif), ImageFormat::Gif)
        .unwrap();
    assert_eq!(take(&gif), Err(ImageError::OtherKind("GIF")));
    for (start, name) in [
        (&b"%PDF-1.7"[..], "PDF"),
        (b"PK\x03\x04", "ZIP"),
        (b"\0\0\0\x1cftypheic", "HEIC"),
        (b"\x1f\x8b\x08", "compressed"),
    ] {
        let why = take(start).unwrap_err();
        assert_eq!(why, ImageError::OtherKind(name));
        assert!(why.to_string().contains(name));
    }
    let png = packed(&bar([0, 0, 0, 255], [0; 4]), ImageFormat::Png);
    let jpeg = packed(&photo(300, 200), ImageFormat::Jpeg);
    let webp = packed(&photo(300, 200), ImageFormat::WebP);
    for file in [&png, &jpeg, &webp] {
        for end in [4, 13, 20, 25, 40, file.len() / 3, file.len() / 2, file.len() - 20] {
            // A photograph cut short may still show its upper part.
            if let Err(why) = take(&file[..end]) {
                assert!(
                    matches!(why, ImageError::Damaged | ImageError::NotAPicture | ImageError::Empty),
                    "{why:?}"
                );
            }
        }
    }
    for empty in [bar([0; 4], [0; 4]), bar([255; 4], [255; 4]), bar([9, 9, 9, 3], [0; 4])] {
        assert_eq!(take(&packed(&empty, ImageFormat::Png)), Err(ImageError::Empty));
    }
    assert_eq!(take(&svg("")), Err(ImageError::Empty));
    for nothing in [&b"<svg"[..], b"<svg><g></svg>", b"<svg/>"] {
        assert!(matches!(take(nothing), Err(ImageError::Damaged | ImageError::Empty)));
    }
    for nothing in [&b"name,type\ncore,switch\n"[..], b"", b"<html><svg/></html>"] {
        assert_eq!(take(nothing), Err(ImageError::NotAPicture));
    }
    let gone = take_in(Source::File("/no/such/file.png".into()), &Cancel::default()).unwrap_err();
    assert!(gone.to_string().contains("not there"));
    let folder = take_in(Source::File(std::env::temp_dir()), &Cancel::default()).unwrap_err();
    assert!(folder.to_string().contains("folder"));
}

#[test]
fn sizes_that_are_not_sane_are_refused_before_anything_is_decoded() {
    let png = packed(&bar([0, 0, 0, 255], [0; 4]), ImageFormat::Png);
    for (w, h) in [(16_384, 16_384), (20_000, 10), (u32::MAX, u32::MAX)] {
        assert_eq!(
            take(&with_size(png.clone(), w, h)),
            Err(ImageError::TooManyPixels { width: w, height: h })
        );
    }
    assert_eq!(take(&with_size(png.clone(), 0, 10)), Err(ImageError::Damaged));
    // A header that lies within what is allowed.
    assert_eq!(take(&with_size(png, 6000, 6000)), Err(ImageError::Damaged));
    assert_eq!(take(&vec![0; MAX_BYTES + 1]), Err(ImageError::TooManyBytes));
    // A bomb: thousands of black pixels to a byte, as many as are allowed.
    let mut bomb = RgbaImage::from_pixel(7000, 7000, Rgba([0, 0, 0, 255]));
    bomb.put_pixel(3500, 3500, Rgba([255; 4]));
    let bomb = packed(&bomb, ImageFormat::Png);
    // Making it takes a while as well, and is not what is measured.
    let began = Instant::now();
    let _ = take(&bomb);
    assert!(began.elapsed() < Duration::from_secs(60), "{:?}", began.elapsed());
}

#[test]
fn a_drawing_gets_in_as_pixels_alone_and_fetches_nothing() {
    let hostile = svg(
        r##"<script>alert(1)</script><style>@import url(https://example.invalid/x.css); rect { fill: url(https://example.invalid/y) }</style>
        <image href="https://example.invalid/z.png" width="90" height="90"/>
        <image xlink:href="file:///etc/hostname" width="90" height="90"/>
        <foreignObject width="90" height="90"><iframe src="https://example.invalid/"/></foreignObject>
        <use href="https://example.invalid/s.svg#a"/>
        <a href="#top"><g id="top"/></a>
        <path d="M150 50h90v60h-90z" fill="#123456" onclick="alert(3)"/>"##,
    );
    let made = take(&hostile).unwrap();
    assert!(made.href.starts_with("data:image/png;") || made.href.starts_with("data:image/webp;"));
    assert_eq!(made.notes, ["It has web content or pictures from elsewhere in it. Those are left out."]);
    // The path is all there is to see.
    assert!((made.width as f32 / made.height as f32 - 1.5).abs() < 0.02, "{made:?}");
    // A picture inside is looked at like any other, and a drawing inside is left out.
    let photo = STANDARD.encode(packed(&bar([200, 30, 30, 255], [255; 4]), ImageFormat::Jpeg));
    let nested = STANDARD.encode(svg("<rect width='400' height='200'/>"));
    let vast = STANDARD.encode(with_size(packed(&bar([0; 4], [0; 4]), ImageFormat::Png), 9000, 9000));
    let inner = |kind: &str, data: &str| {
        take(&svg(&format!(r#"<image width="400" height="200" href="data:image/{kind};base64,{data}"/>"#)))
    };
    assert!(inner("jpeg", &photo).is_ok());
    assert_eq!(inner("svg+xml", &nested), Err(ImageError::Empty));
    assert_eq!(inner("png", &vast), Err(ImageError::Empty));
}

#[test]
fn drawings_made_to_never_end_are_refused_in_time() {
    let began = Instant::now();
    let deep = svg(&format!("{}{}", "<g>".repeat(100_000), "</g>".repeat(100_000)));
    assert_eq!(take(&deep), Err(ImageError::TooComplicated));
    let many = svg(&"<rect width='1' height='1'/>".repeat(150_000));
    assert_eq!(take(&many), Err(ImageError::TooComplicated));
    let laughs = br#"<!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;">]><svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><title>&c;&c;</title><path d="M0 0h9v9z"/></svg>"#;
    assert_eq!(take(laughs), Err(ImageError::Entities));
    let secret = br#"<!DOCTYPE svg [<!ENTITY a SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg" width="99" height="99"><text y="50">&a;</text></svg>"#;
    assert_eq!(take(secret), Err(ImageError::Entities));
    // Ten to the power of twelve, in a few lines, by use, by pattern and by clip.
    let nest = |one: &dyn Fn(usize) -> String| {
        (1..=12).map(one).collect::<String>()
            + r##"<use href="#g12"/><rect width="9" height="9" fill="url(#g12)"/>"##
    };
    let uses = nest(&|n| format!("<g id='g{n}'>{}</g>", format!("<use href='#g{}'/>", n - 1).repeat(10)));
    let patterns = nest(&|n| {
        format!(
            "<pattern id='g{n}' width='9' height='9'>{}</pattern>",
            format!("<rect width='9' height='9' fill='url(#g{})'/>", n - 1).repeat(10)
        )
    });
    for bomb in [uses, patterns] {
        assert_eq!(
            take(&svg(&format!("<rect id='g0' width='4' height='4'/>{bomb}"))),
            Err(ImageError::TooComplicated)
        );
    }
    assert_eq!(
        take(&svg("<g id='a'><use href='#b'/></g><g id='b'><use href='#a'/></g>")),
        Err(ImageError::TooComplicated)
    );
    // Through a style sheet, where it is not seen until it is drawn.
    let sly = (1..=9).map(|n| {
        format!("<style>.c{n}{{fill:url(#s{})}}</style><pattern id='s{n}' width='9' height='9' patternUnits='userSpaceOnUse'>{}</pattern>", n - 1, format!("<rect class='c{n}' width='9' height='9'/>").repeat(12))
    });
    let sly = format!(
        "<pattern id='s0' width='9' height='9'><rect width='5' height='5'/></pattern>{}<rect width='400' height='200' style='fill:url(#s9)'/>",
        sly.collect::<String>()
    );
    let _ = take(&svg(&sly));
    let blur = "<filter id='f'><feTurbulence numOctaves='90'/></filter><rect width='400' height='200' filter='url(#f)'/>";
    assert_eq!(take(&svg(&blur.repeat(40))), Err(ImageError::TooComplicated));
    // A page as wide as the sky.
    let sky = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1e30" height="1e30" viewBox="0 0 1e30 1e30"><rect width="5e29" height="5e29"/></svg>"#;
    let _ = take(sky);
    let thin = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1e38 0 1e38 1e-30"><rect width="5" height="5"/></svg>"#;
    let _ = take(thin);
    // Only one of them has to be given up on.
    let most = nexmap_images::PATIENCE + Duration::from_secs(50);
    assert!(began.elapsed() < most, "{:?}", began.elapsed());
}

/// Random bytes, and sound files with a few bytes changed. The same every run.
#[test]
fn whatever_the_bytes_there_is_an_answer() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let small = image::imageops::thumbnail(&photo(300, 200), 90, 60);
    let sound = [
        packed(&small, ImageFormat::Png),
        packed(&small, ImageFormat::Jpeg),
        packed(&small, ImageFormat::WebP),
        LIGHT.to_vec(),
    ];
    let rounds = std::env::var("NEXMAP_FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let mut answers = [0usize; 2];
    for n in 0..rounds {
        let mut bytes = sound[n % sound.len()].clone();
        match n % 9 {
            0 => bytes = (0..random(3000)).map(|_| random(256) as u8).collect(),
            1 => bytes.truncate(random(bytes.len())),
            _ => {
                for _ in 0..=random(6) {
                    let at = random(bytes.len());
                    bytes[at] = random(256) as u8;
                }
            }
        }
        match take(&bytes) {
            Ok(made) => {
                answers[0] += 1;
                assert!(OpenPicture::read(&made.id, &made.href).is_some());
            }
            Err(why) => {
                answers[1] += 1;
                assert!(!matches!(why, ImageError::TooSlow | ImageError::Stopped), "{n}: {why:?}");
            }
        }
        // The same bytes said to come from a design.
        let href = format!("data:image/png;base64,{}", STANDARD.encode(&bytes));
        assert!(OpenPicture::read("sha256-00", &href).is_none());
    }
    assert!(answers.iter().all(|n| *n > 0), "{answers:?}");
}

#[test]
fn what_is_read_out_of_a_design_must_be_what_was_put_in() {
    let made = take(LIGHT).unwrap();
    assert!(OpenPicture::read(&made.id, &made.href).is_some());
    let other = take(DARK).unwrap();
    assert!(OpenPicture::read(&made.id, &other.href).is_none(), "another picture under its name");
    let jpeg = packed(&photo(90, 60), ImageFormat::Jpeg);
    for href in [
        String::new(),
        "https://example.invalid/a.png".into(),
        "data:image/png;base64,!!!!".into(),
        "data:image/png;base64,AAAA".into(),
        "data:text/html;base64,PGI+".into(),
        format!("data:image/svg+xml;base64,{}", STANDARD.encode(LIGHT)),
        format!("data:image/png;base64,{}", STANDARD.encode(jpeg)),
        made.href.replace("base64,", "base64,\n"),
        format!("data:image/png;base64,{}", "A".repeat(MOST_KEPT * 2)),
    ] {
        assert!(OpenPicture::read(&made.id, &href).is_none());
    }
}

#[test]
fn a_plate_stands_only_behind_what_would_be_lost() {
    let (light, dark) = (open(LIGHT), open(DARK));
    assert_eq!((light.plate(PAPER), dark.plate(NIGHT)), (None, None));
    // Dark letters on black are lost even though the round mark beside them is not.
    assert!(light.plate(NIGHT).is_some_and(|p| p[0] > 200));
    assert!(dark.plate(PAPER).is_some_and(|p| p[0] < 80));
    let plate = |colour, ground| open(&packed(&bar(colour, [0; 4]), ImageFormat::Png)).plate(ground);
    assert!(plate([255; 4], PAPER).is_some() && plate([255; 4], NIGHT).is_none());
    assert!(plate([0, 0, 0, 255], NIGHT).is_some() && plate([0, 0, 0, 255], PAPER).is_none());
    // Half clear black on white is grey, and on black it is nothing.
    assert!(plate([0, 0, 0, 120], PAPER).is_none() && plate([0, 0, 0, 90], NIGHT).is_some());
    // Bright yellow is lost on white, and orange is not.
    assert!(plate([255, 220, 60, 255], PAPER).is_some_and(|p| p[0] < 80));
    assert!(plate([234, 88, 12, 255], PAPER).is_none() && plate([255, 220, 60, 255], NIGHT).is_none());
    // Black on the blue of a blueprint, and navy on black, are too close.
    assert!(
        plate([0, 0, 0, 255], [0x12, 0x3e, 0x6b]).is_some() && plate([26, 58, 138, 255], NIGHT).is_some()
    );
    // One that brings its own ground needs nothing, whatever that is.
    for ground in [[255u8; 4], [0, 0, 0, 255]] {
        let own = open(&packed(&bar([90, 140, 230, 255], ground), ImageFormat::Png));
        assert_eq!((own.plate(PAPER), own.plate(NIGHT)), (None, None));
    }
    // White letters inside a red square are not its outline.
    let badge = RgbaImage::from_fn(300, 300, |x, y| {
        Rgba(match (x, y) {
            (60..240, 120..180) => [255; 4],
            (20..280, 20..280) => [190, 20, 30, 255],
            _ => [0; 4],
        })
    });
    assert_eq!(open(&packed(&badge, ImageFormat::Png)).plate(PAPER), None);
}

#[test]
fn a_smaller_copy_keeps_its_colour_to_the_edge() {
    let logo = open(DARK);
    for (w, h) in [(200, 200), (64, 18), (16, 16)] {
        let small = logo.small(w, h);
        assert!(small.width() <= w && small.height() <= h);
        // No dark fringe round the white letters, which are the right two thirds.
        let letters = small.enumerate_pixels().filter(|(x, ..)| *x > small.width() * 45 / 100);
        assert!(letters.filter(|(.., p)| p.0[3] > 24).all(|(.., p)| p.0[0] > 225));
    }
}

#[test]
fn a_colour_profile_is_followed_and_not_kept() {
    // sRGB with red and blue the other way round.
    let mut swapped = moxcms::ColorProfile::new_srgb();
    std::mem::swap(&mut swapped.red_colorant, &mut swapped.blue_colorant);
    let profile = swapped.encode().unwrap();
    let mut png = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut png);
    image::ImageEncoder::set_icc_profile(&mut encoder, profile).unwrap();
    DynamicImage::ImageRgba8(bar([250, 10, 10, 255], [0; 4])).write_with_encoder(encoder).unwrap();
    let colour = open(&png).small(10, 10).get_pixel(5, 1).0;
    assert!(colour[2] > 200 && colour[0] < 60, "{colour:?}");
}

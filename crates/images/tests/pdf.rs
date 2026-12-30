//! Floor plans from PDF files, through a process of their own as in the app. Every plan here was
//! drawn for these tests, with invented names.

#![allow(clippy::unwrap_used)]

use std::{
    fmt::Write as _,
    sync::Once,
    time::{Duration, Instant},
};

use nexmap_images::{
    Cancel, PATIENCE, RgbaImage, Source,
    pdf::{Drawing, MAX_PAGES, Pages, PdfError, PdfFile, Plan, SMALL_AT_ONCE, is_pdf},
    worker,
};
use nexmap_picture::{Lying, Part, Pixels, Use};

const CAIRO: &[u8] = include_bytes!("plans/cairo-a3.pdf");
const QT: &[u8] = include_bytes!("plans/qt-a2.pdf");
const OFFICE: &[u8] = include_bytes!("plans/office-a2.pdf");
const HATCH: &[u8] = include_bytes!("plans/hatch-a3.pdf");
const SCAN: &[u8] = include_bytes!("plans/scan-a3.pdf");

fn open(bytes: &[u8]) -> Result<PdfFile, PdfError> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| worker::use_program(env!("CARGO_BIN_EXE_read-picture").into()));
    PdfFile::open(Source::Bytes(bytes.to_vec()))
}

fn pages(bytes: &[u8]) -> Result<Pages, PdfError> {
    open(bytes)?.pages(1, &Cancel::default())
}

fn page(bytes: &[u8], number: u32) -> Result<Plan, PdfError> {
    open(bytes)?.page(number, &Cancel::default())
}

/// A file made of these objects, counted from one. The first is the catalogue.
fn file(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut places = String::new();
    for (at, object) in objects.iter().enumerate() {
        let _ = writeln!(places, "{:010} 00000 n ", out.len());
        out.extend(format!("{} 0 obj\n", at + 1).bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let (count, start) = (objects.len() + 1, out.len());
    let end = format!(
        "xref\n0 {count}\n0000000000 65535 f \n{places}trailer\n<</Size {count}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n"
    );
    out.extend(end.bytes());
    out
}

fn stream(about: &str, inside: &[u8]) -> Vec<u8> {
    let mut out = format!("<<{about}/Length {}>>stream\n", inside.len()).into_bytes();
    out.extend(inside);
    out.extend(b"\nendstream");
    out
}

/// One page of A3, unless `about` says otherwise, with more objects from the sixth on.
fn sheet(content: &str, about: &str, more: &[Vec<u8>]) -> Vec<u8> {
    let page = format!(
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 1190.55 841.89]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>/XObject<</X 6 0 R>>/Properties<</Off 6 0 R/On 7 0 R>>>>{about}>>"
    );
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[6 0 R 7 0 R]/D<</OFF[6 0 R]>>>>/OpenAction<</S/JavaScript/JS(app.alert\\(1\\))>>/AA<</WC<</S/Launch/F(/bin/sh)>>>>>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        page.into_bytes(),
        stream("", content.as_bytes()),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_vec(),
    ];
    objects.extend_from_slice(more);
    file(&objects)
}

/// How a plan looks once it is in a design.
fn drawn(plan: &Plan, longest: f64) -> RgbaImage {
    let bytes = nexmap_picture::embedded(&plan.drawing.href()).unwrap();
    let wanted = Use::Print { width: longest / 2., height: longest / 2. };
    let drawn = nexmap_picture::to_draw(&bytes, wanted, 25_000_000).unwrap();
    RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba).unwrap()
}

/// In how many of 900 places one picture has something and the other is blank. Thin lines are
/// darker in a small picture, so how dark a place is says nothing.
fn apart(a: &RgbaImage, b: &RgbaImage) -> usize {
    let darkest = |picture: &RgbaImage, x: u32, y: u32| {
        let (w, h) = picture.dimensions();
        let rows = y * h / 30..(y + 1) * h / 30;
        let columns = x * w / 30..(x + 1) * w / 30;
        let dark = rows.flat_map(|row| columns.clone().map(move |at| (at, row)));
        dark.map(|(at, row)| picture.get_pixel(at, row).0[1]).min().unwrap()
    };
    let differs = |x, y| {
        let (a, b) = (darkest(a, x, y), darkest(b, x, y));
        (a < 160 && b > 250) || (b < 160 && a > 250)
    };
    (0..900).filter(|n| differs(n % 30, n / 30)).count()
}

fn shapes(plan: &Plan) -> &str {
    match &plan.drawing {
        Drawing::Shapes(svg) => svg,
        Drawing::Pixels { .. } => panic!("{:?}", plan.notes),
    }
}

#[test]
fn plans_from_other_programs_stay_shapes_with_their_paper_and_scale() {
    for (name, bytes, paper, size, scale) in [
        ("cairo", CAIRO, "A3", (420., 297.), 50.),
        ("hatch", HATCH, "A3", (420., 297.), 50.),
        ("qt", QT, "A2", (594., 420.), 100.),
        ("office", OFFICE, "A2", (594., 420.), 100.),
    ] {
        let listed = pages(bytes).unwrap();
        assert_eq!((listed.count, listed.pages.len()), (1, 1), "{name}");
        assert_eq!(listed.pages[0].paper(), Some(paper), "{name}");
        let plan = page(bytes, 1).unwrap();
        assert!((plan.width_mm - size.0).abs() < 0.5 && (plan.height_mm - size.1).abs() < 0.5, "{name}");
        assert_eq!(plan.scales[0].ratio, scale, "{name}: {:?}", plan.scales);
        assert!(plan.scales[0].written.starts_with("1:"), "{name}: {:?}", plan.scales);
        let svg = shapes(&plan);
        assert!(!svg.contains("<text") && !svg.contains("<image"), "{name}");
        // The other way round to draw the page has never seen these shapes.
        let small = listed.pages[0].small.as_ref().unwrap();
        let large = drawn(&plan, 640.);
        let (same, turned) = (apart(&large, small), apart(&image::imageops::rotate180(&large), small));
        assert!(same < 20 && turned > 80, "{name}: {same} and {turned}");
    }
}

#[test]
fn a_scan_is_kept_as_pixels_fine_enough_to_read() {
    let plan = page(SCAN, 1).unwrap();
    let Drawing::Pixels { kind, width, height, ref bytes } = plan.drawing else { panic!("shapes") };
    assert_eq!((kind, width > 4000, height > 2900), ("image/png", true, true));
    assert!(bytes.len() < 1 << 20);
    assert!(plan.notes[0].contains("scan"), "{:?}", plan.notes);
    let small = pages(SCAN).unwrap().pages.remove(0).small.unwrap();
    let same = apart(&drawn(&plan, 640.), &small);
    assert!(same < 20, "{same}");
}

#[test]
fn pages_lie_as_they_are_read_and_are_cut_as_they_are_shown() {
    // A black square in the lower left corner of the sheet, as it is written.
    let square = "0 0 200 200 re f 0 0 1 RG 4 w 300 300 400 200 re S";
    let dark = |bytes: &[u8]| {
        let plan = page(bytes, 1).unwrap();
        let picture = drawn(&plan, 420.);
        let (w, h) = picture.dimensions();
        let at = |x, y| picture.get_pixel(x, y).0[0] < 128;
        let corners = [at(9, 9), at(w - 9, 9), at(9, h - 9), at(w - 9, h - 9)];
        (plan.width_mm.round(), plan.height_mm.round(), corners.map(u8::from))
    };
    assert_eq!(dark(&sheet(square, "", &[])), (420., 297., [0, 0, 1, 0]));
    assert_eq!(dark(&sheet(square, "/Rotate 90", &[])), (297., 420., [1, 0, 0, 0]));
    assert_eq!(dark(&sheet(square, "/Rotate 180", &[])), (420., 297., [0, 1, 0, 0]));
    assert_eq!(dark(&sheet(square, "/Rotate -90", &[])), (297., 420., [0, 0, 0, 1]));
    let cut = "/CropBox[100 100 383.46 383.46]";
    assert_eq!(dark(&sheet(square, cut, &[])), (100., 100., [0, 0, 1, 0]));
    assert_eq!(dark(&sheet(square, "/UserUnit 2", &[])), (840., 594., [0, 0, 1, 0]));
}

#[test]
fn a_layer_that_is_off_is_not_drawn_and_nothing_that_acts_comes_along() {
    let layers = [b"<</Type/OCG/Name(Off)>>".to_vec(), b"<</Type/OCG/Name(On)>>".to_vec()];
    let content = "/OC /Off BDC 1 0 0 rg 0 0 500 500 re f EMC /OC /On BDC 0 0 1 rg 600 100 200 200 re f EMC";
    let link =
        "/Annots[<</Type/Annot/Subtype/Link/Rect[0 0 500 500]/A<</S/URI/URI(https://example.invalid/)>>>>]";
    let plan = page(&sheet(content, link, &layers), 1).unwrap();
    let svg = shapes(&plan);
    assert!(svg.contains("#0000ff") && !svg.contains("#ff0000"), "{svg}");
    for word in ["alert", "script", "example.invalid", "/bin/sh", "href"] {
        assert!(!svg.contains(word), "{word}");
    }
}

#[test]
fn the_file_may_say_its_scale_itself() {
    let measure = "/VP[<</Type/Viewport/BBox[0 0 100 100]/Measure<</Subtype/RL/R(1:5)/X[<</U(mm)/C 1.7639>>]>>>><</Type/Viewport/BBox[0 0 1190 841]/Measure<</Subtype/RL/R(1 mm = 0.2 m)/X[<</U(m)/C 0.0705556>>]>>>>]";
    let plan = page(&sheet("0 0 200 200 re S", measure, &[]), 1).unwrap();
    let found: Vec<(f64, &str)> = plan.scales.iter().map(|s| (s.ratio.round(), s.written.as_str())).collect();
    assert_eq!(found, [(200., "1 mm = 0.2 m"), (5., "1:5")]);
}

/// A page that is painted all over with these colours.
fn shaded(shading: &str) -> Plan {
    let bytes = String::from_utf8(sheet("/S sh", "", &[])).unwrap();
    let with = format!("/Shading<</S<</ColorSpace/DeviceRGB{shading}>>>>/Properties");
    page(bytes.replace("/Properties<<", &format!("{with}<<")).as_bytes(), 1).unwrap()
}

#[test]
fn runs_of_colour_stay_shapes_where_an_svg_has_them_and_are_pixels_elsewhere() {
    let colours = "/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>";
    let at = |picture: &RgbaImage, x: u32, y: u32| {
        let [r, _, b, _] = picture.get_pixel(picture.width() * x / 100, picture.height() * y / 100).0;
        (r, b)
    };
    let along = shaded(&format!("/ShadingType 2/Coords[0 0 1190 0]{colours}"));
    assert!(shapes(&along).contains("<linearGradient"));
    let picture = drawn(&along, 400.);
    let (left, middle, right) = (at(&picture, 2, 50), at(&picture, 50, 50), at(&picture, 98, 50));
    assert!(left.0 > 240 && left.1 < 15 && right.0 < 15 && right.1 > 240, "{left:?} {right:?}");
    assert!(middle.0.abs_diff(127) < 8 && middle.1.abs_diff(127) < 8, "{middle:?}");
    // It ends where it says, with white around it.
    let round = shaded(&format!("/ShadingType 3/Coords[595 421 0 595 421 200]{colours}"));
    assert!(shapes(&round).contains("<radialGradient"));
    let picture = drawn(&round, 400.);
    assert!(at(&picture, 50, 50).0 > 240 && at(&picture, 65, 50).1 > 200, "{:?}", at(&picture, 65, 50));
    assert_eq!(at(&picture, 90, 50), (255, 255));
    // From one circle to another beside it.
    let cone = shaded(&format!("/ShadingType 3/Coords[200 421 50 900 421 90]{colours}"));
    assert!(matches!(cone.drawing, Drawing::Pixels { .. }) && cone.notes[0].contains("effects"));
}

/// Where the tile of a hatch begins is up to the file, and it must not move what is in it.
#[test]
fn a_hatch_that_begins_elsewhere_is_drawn_where_it_belongs() {
    let tile =
        "/PatternType 1/PaintType 1/TilingType 1/BBox[300 200 400 300]/XStep 100/YStep 100/Resources<<>>";
    let tile = stream(tile, b"1 0 0 rg 300 200 50 50 re f");
    let bytes = String::from_utf8(sheet("/Pattern cs /P scn 0 0 1000 800 re f", "", &[tile])).unwrap();
    let plan = page(bytes.replace("/XObject<</X", "/Pattern<</P").as_bytes(), 1).unwrap();
    assert!(shapes(&plan).contains("<pattern"));
    let picture = drawn(&plan, 1190.);
    let scale = f64::from(picture.width()) / 1190.55;
    // Counted from below, as the file does.
    let at = |x: f64, y: f64| {
        let [_, g, b, _] = picture.get_pixel((x * scale) as u32, ((841.89 - y) * scale) as u32).0;
        (g, b)
    };
    for (x, y) in [(25., 25.), (325., 225.), (925., 725.)] {
        assert_eq!((at(x, y), at(x + 50., y), at(x, y + 50.)), ((0, 0), (255, 255), (255, 255)), "{x} {y}");
    }
}

fn many(count: usize) -> Vec<u8> {
    let kids: String = (0..count).map(|n| format!("{} 0 R ", n + 3)).collect();
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Count {count}/Kids[{kids}]>>").into_bytes(),
    ];
    objects.extend((0..count).map(|_| b"<</Type/Page/MediaBox[0 0 200 200]>>".to_vec()));
    file(&objects)
}

#[test]
fn many_pages_are_listed_and_drawn_a_few_at_a_time() {
    let bytes = many(MAX_PAGES + 50);
    let listed = pages(&bytes).unwrap();
    assert_eq!((listed.count as usize, listed.pages.len()), (MAX_PAGES + 50, MAX_PAGES));
    assert_eq!(listed.pages.iter().filter(|page| page.small.is_some()).count(), SMALL_AT_ONCE);
    let later = open(&bytes).unwrap().pages(500, &Cancel::default()).unwrap();
    assert!(later.pages[499].small.is_some() && later.pages[0].small.is_none());
    assert_eq!(page(&bytes, 0), Err(PdfError::NoSuchPage(0)));
    assert_eq!(page(&bytes, 2000), Err(PdfError::NoSuchPage(2000)));
    assert_eq!(page(&bytes, 3), Err(PdfError::Empty));
}

/// `count` spaces, packed as tightly as deflate can.
fn bomb(count: usize) -> Vec<u8> {
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let piece = vec![b' '; 1 << 20];
    for _ in 0..count >> 20 {
        std::io::Write::write_all(&mut packer, &piece).unwrap();
    }
    packer.finish().unwrap()
}

#[test]
fn files_made_to_do_harm_are_ended_in_words() {
    for text in [&b""[..], b"hello", b"<svg/>"] {
        assert!(!is_pdf(text));
        assert_eq!(open(text).err(), Some(PdfError::NotAPdf));
    }
    assert_eq!(pages(b"%PDF-1.7\n"), Err(PdfError::Damaged));
    let root = b"<</Type/Catalog/Pages 2 0 R>>".to_vec();
    let round = b"<</Type/Pages/Kids[2 0 R 3 0 R]/Count 9>>".to_vec();
    assert_eq!(pages(&file(&[root.clone(), round.clone(), round])), Err(PdfError::NoPages));
    // Five kilometres on a side.
    let large = sheet("0 0 9 9 re f", "/MediaBox[0 0 14400000 14400000]", &[]);
    let large = String::from_utf8_lossy(&large).replace("/MediaBox[0 0 1190.55 841.89]", "");
    assert!(pages(large.as_bytes()).unwrap().pages[0].small.is_none());
    assert!(matches!(page(large.as_bytes(), 1), Err(PdfError::PageSize { .. })));
    // It unpacks to three gigabytes.
    let mut objects = vec![
        root,
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/MediaBox[0 0 600 400]/Contents 4 0 R>>".to_vec(),
    ];
    objects.push(stream("/Filter/FlateDecode", &bomb(3 << 30)));
    let heavy = file(&objects);
    let listed = pages(&heavy).unwrap();
    assert!(listed.pages[0].small.is_none() && listed.count == 1);
    assert_eq!(page(&heavy, 1), Err(PdfError::TooHeavy));
    // A picture of so many pixels that there is no memory for one of them.
    let huge = stream(
        "/Type/XObject/Subtype/Image/Width 4000000/Height 4000000/ColorSpace/DeviceGray/BitsPerComponent 1",
        b"\0",
    );
    let outcome = page(&sheet("900 0 0 800 0 0 cm /X Do", "", &[huge]), 1);
    assert!(matches!(outcome, Err(PdfError::TooHeavy | PdfError::Empty)), "{outcome:?}");
}

/// Each form draws the next one four times. It would end after more years than there have been.
#[test]
fn a_page_that_never_ends_is_ended_and_can_be_stopped() {
    let forms = |at: usize| {
        let next = format!(
            "/Type/XObject/Subtype/Form/BBox[0 0 600 400]/Resources<</XObject<</X {} 0 R>>>>",
            at + 7
        );
        stream(&next, b"/X Do /X Do /X Do /X Do")
    };
    let mut more: Vec<Vec<u8>> = (0..40).map(forms).collect();
    more.push(stream("/Type/XObject/Subtype/Form/BBox[0 0 600 400]", b"0 0 9 9 re f"));
    let file = open(&sheet("/X Do", "", &more)).unwrap();
    let cancel = Cancel::default();
    let other = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        other.stop();
    });
    let began = Instant::now();
    assert_eq!(file.page(1, &cancel), Err(PdfError::Stopped));
    assert!(began.elapsed() < Duration::from_secs(5));
    // Waiting for the end is for a build that is optimised, where it is ten seconds.
    if PATIENCE <= Duration::from_secs(10) {
        assert_eq!(file.page(1, &Cancel::default()), Err(PdfError::TooSlow));
        assert!(began.elapsed() < PATIENCE + Duration::from_secs(6));
    }
}

/// Whatever is damaged, there is an answer in words or a plan that opens.
#[test]
fn damage_anywhere_does_no_harm() {
    let layers = [b"<</Type/OCG>>".to_vec(), b"<</Type/OCG>>".to_vec()];
    let content = "BT /F 20 Tf 100 100 Td (Scale 1:50) Tj ET 5 w 0 0 1 rg 10 10 m 500 400 l 700 90 l b* q 1 0 0 1 9 9 cm 20 20 90 90 re W n 0 0 300 300 re f Q";
    let plain = sheet(content, "", &layers);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let began = Instant::now();
    let (mut whole, mut refused) = (0, 0);
    for round in 0..400 {
        // Most in the plain one, where each byte means something.
        let mut bytes = [&plain, &plain[..], CAIRO, HATCH, QT, SCAN][round % 6].to_vec();
        for _ in 0..=random(8) {
            let at = random(bytes.len());
            match random(5) {
                0 => bytes[at] = random(256) as u8,
                1 => bytes[at] ^= 1 << random(8),
                2 => bytes.truncate(at.max(10)),
                3 => {
                    let to = (at + random(60)).min(bytes.len());
                    let piece = bytes[at..to].to_vec();
                    let there = random(bytes.len());
                    bytes.splice(there..there, piece);
                }
                _ => {
                    let digits = bytes.iter().enumerate().filter(|(_, b)| b.is_ascii_digit());
                    let digits: Vec<usize> = digits.map(|(at, _)| at).take(3000).collect();
                    if !digits.is_empty() {
                        bytes[digits[random(digits.len())]] = b'0' + random(10) as u8;
                    }
                }
            }
        }
        match page(&bytes, 1) {
            Ok(plan) => {
                whole += 1;
                assert!(plan.width_mm > 0. && drawn(&plan, 200.).width() > 0);
            }
            Err(why) => {
                refused += 1;
                assert!(why.to_string().ends_with('.') && why != PdfError::NoProcess, "{why:?}");
            }
        }
        if began.elapsed() > Duration::from_secs(40) {
            break;
        }
    }
    assert!(whole > 20 && refused > 5, "{whole} and {refused}");
}

/// A floor of a page goes to others without the rest of the page. It has to look as it did.
#[test]
fn a_part_of_a_page_is_cut_without_a_change_to_be_seen() {
    for bytes in [CAIRO, QT, OFFICE, HATCH] {
        let plan = page(bytes, 1).unwrap();
        let whole = shapes(&plan);
        for [x, y, w, h] in [[0.06, 0.08, 0.5, 0.55], [0.4, 0.3, 0.35, 0.6]] {
            let high = plan.height_mm / plan.width_mm;
            let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|[x, y]| [x, y * high]);
            let (cut, place) = nexmap_picture::cut(whole.as_bytes(), Part { corners }).unwrap().unwrap();
            assert!(cut.href.starts_with("data:image/svg+xml"));
            let left = nexmap_picture::embedded(&cut.href).unwrap();
            assert!(left.len() < whole.len() * 5 / 4, "{} of {}", left.len(), whole.len());
            assert!((place.width - 1.).abs() < 1e-3 && place.x.abs() < 1e-3, "{place:?}");
            let wide = 1600.;
            let width = (w * wide) as u32;
            let height = (cut.height / cut.width * w * wide) as u32;
            let high = y * high * wide;
            let before = Lying { turn: 0., wide, x: -x * wide, y: -high, width, height };
            let after = Lying { wide: w * wide, x: 0., y: 0., ..before };
            let before = nexmap_picture::to_lie(whole.as_bytes(), before).unwrap();
            let after = nexmap_picture::to_lie(&left, after).unwrap();
            // Within a pixel, as a line that is drawn from another beginning is rounded another way.
            let at = |of: &Pixels, x: u32, y: u32| {
                let n = ((y * width + x) * 4) as usize;
                [0, 1, 2].map(|c| of.rgba[n + c])
            };
            let same = |x: u32, y: u32| {
                let one = at(&before, x, y);
                let near = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)));
                near.map(|(x, y)| at(&after, x, y))
                    .any(|b| one.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 40))
            };
            let inner = (3..height - 3).flat_map(|y| (3..width - 3).map(move |x| (x, y)));
            let off = inner.filter(|(x, y)| !same(*x, *y)).count() as u32;
            assert!(off * 10_000 < width * height, "{off} of {}", width * height);
        }
    }
}

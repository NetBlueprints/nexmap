//! Pages under floors, on their way to somebody else. What is written on them for nobody to see is in
//! red here, so that it is found in pixels as well. All words are invented.

#![allow(clippy::unwrap_used)]

use nexmap_app::transfer::{Choices, Kind, RackPicture, make_as};
use nexmap_images::{Cancel, Source, pdf::PdfFile, worker};
use nexmap_model::{Document, Picture, Rect};
use nexmap_picture::Use;

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400">
    <rect x="5" y="5" width="590" height="390" fill="none" stroke="#000" stroke-width="3"/>
    <g id="Tenants of Quarry House"><text x="40" y="60" font-size="30" fill="#ff0000">Anna Field</text></g>
    <rect x="30" y="30" width="300" height="45" fill="#003399"/>
    <text x="40" y="120" font-size="30" fill="#ff0000" opacity="0">Vault code</text>
    <text x="40" y="160" font-size="30" fill="#ff0000" visibility="hidden">Guard rota</text>
    <text x="40" y="200" font-size="30" fill="#ffffff">In white</text>
    <text x="900" y="200" font-size="30" fill="#ff0000">Beside the page</text></svg>"##;

/// Words under a box, in no colour, in white and outside the page.
const PDF: &str = "0 0 0 RG 3 w 5 5 590 390 re S \
    BT /F 30 Tf 1 0 0 rg 40 340 Td (Anna Field) Tj ET 0 0.2 0.6 rg 30 325 300 45 re f \
    BT 3 Tr /F 30 Tf 1 0 0 rg 40 280 Td (Vault code) Tj ET \
    BT 0 Tr /F 30 Tf 1 1 1 rg 40 200 Td (In white) Tj ET \
    BT /F 30 Tf 1 0 0 rg 900 200 Td (Beside the page) Tj ET";

fn pdf() -> Vec<u8> {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 400]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>"
            .to_owned(),
        format!("<</Length {}>>stream\n{PDF}\nendstream", PDF.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
    ];
    let mut out = "%PDF-1.7\n".to_owned();
    let mut places = String::new();
    for (at, object) in objects.iter().enumerate() {
        places += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", at + 1);
    }
    let start = out.len();
    out += &format!(
        "xref\n0 6\n0000000000 65535 f \n{places}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n"
    );
    out.into_bytes()
}

/// A floor over each page, whole and with only a part of it shown.
fn floors() -> Vec<Document> {
    worker::use_program(env!("CARGO_BIN_EXE_nexmap").into());
    let read = nexmap_picture::read(SVG).unwrap();
    let svg = nexmap_ground::picture::keep(&read.href, read.width, read.height).unwrap();
    let file = PdfFile::open(Source::Bytes(pdf())).unwrap();
    let page = file.page(1, &Cancel::default()).unwrap();
    let (width, height) = ((page.width_mm * 100.).round(), (page.height_mm * 100.).round());
    let pdf = nexmap_ground::picture::keep(&page.drawing.href(), width, height).unwrap();
    let mut out = Vec::new();
    for picture in [svg, pdf] {
        for part in [1., 0.7] {
            let mut doc = Document::new("Plan");
            let plan = nexmap_ground::plans::begin_over(&mut doc, &picture).unwrap();
            let own = doc.floor_plans.get(plan.as_str()).unwrap();
            let to = Rect { x: 0., y: 0., width: own.width * part, height: own.height * part };
            nexmap_ground::plans::crop(&mut doc, &plan, to).unwrap();
            out.push(doc);
        }
    }
    out
}

/// Whether there is red in it, and whether there is the blue of the box.
fn colours(href: &str) -> (bool, bool) {
    let bytes = nexmap_picture::embedded(href).unwrap();
    let pixels = nexmap_picture::to_draw(&bytes, Use::Screen, 100_000_000).unwrap();
    let has = |of: fn(&[u8; 4]) -> bool| pixels.rgba.as_chunks::<4>().0.iter().any(of);
    (has(|p| p[0] > 150 && p[1] < 90), has(|p| p[2] > 120 && p[0] < 40))
}

fn picture(doc: &Document) -> Picture {
    let lies = doc.floor_plans.at(0).unwrap().picture.clone().unwrap();
    doc.picture_or_drawing(&lies.picture_id).unwrap()
}

#[test]
fn a_safe_copy_has_pixels_of_what_is_seen_of_a_page_and_nothing_else() {
    for doc in floors() {
        let own = picture(&doc);
        assert!(own.href.starts_with("data:image/svg"), "or there is nothing to test");
        let choices = Choices {
            kind: Kind::SafeCopy,
            keep_floors: true,
            keep_floor_pictures: true,
            ..Default::default()
        };
        let made = [0; 2].map(|_| make_as(&doc, &choices).unwrap().bytes);
        let made = made.map(|bytes| picture(&nexmap_model::load(&bytes).unwrap().document));
        assert!(made[0].id != own.id && made[0].id != made[1].id);
        assert!(!made[0].href.starts_with("data:image/svg"));
        assert_eq!(colours(&made[0].href), (false, true));
    }
}

#[test]
fn a_floor_as_an_svg_has_its_page_in_pixels_and_the_rest_as_shapes() {
    for doc in floors() {
        let choices = Choices { kind: Kind::Floor, rack_picture: RackPicture::Svg, ..Default::default() };
        let made = String::from_utf8(make_as(&doc, &choices).unwrap().bytes).unwrap();
        assert!(!made.contains("data:image/svg") && !made.contains("Quarry") && made.contains("<text"));
        let from = made.find("data:image/").unwrap();
        let href = &made[from..from + made[from..].find('"').unwrap()];
        assert_eq!(colours(href), (false, true));
    }
}

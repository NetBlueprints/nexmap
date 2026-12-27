//! The project's logo on what is exported: always in a place of its own, never over the
//! drawing, in its own colours and proportions.

use std::{fmt::Write as _, rc::Rc};

use nexmap_art::Rgb;
use nexmap_images::OpenPicture;
use nexmap_model::{Document, LogoSide, Rect};

use crate::{
    colour::{WHITE, lightness},
    draw::{Affine, Anchor, Drawing, Item, Paint},
    names,
    svg::escape,
};

/// The most pixels of a logo that go into a file: sharp in print at the size it is shown.
const PIXELS: (u32, u32) = (900, 450);
/// Enough for the head of a web page, on a screen with fine pixels.
const PAGE: (u32, u32) = (480, 144);
/// The dark of the web pages made here.
const PAGE_DARK: Rgb = [0x0a; 3];

/// Whose design it is, made fit to print.
pub(crate) fn organisation(document: &Document) -> String {
    let name = document.project.logo.as_ref().and_then(|logo| logo.organisation.as_deref());
    names::short(name.unwrap_or_default(), 80)
}

fn open(document: &Document, ground: Rgb) -> Option<OpenPicture> {
    let side = if lightness(ground) < 0.5 { LogoSide::Dark } else { LogoSide::Light };
    let logos = document.logos();
    // A damaged picture is as good as none, so the other may stand in for it.
    let both = [logos.get(side), logos.get(side.other())];
    both.into_iter().flatten().find_map(|picture| OpenPicture::read(picture.id.as_str(), &picture.href))
}

/// A logo made ready to be drawn on one background.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    href: Rc<str>,
    /// Pixels in it.
    size: (f64, f64),
    /// What it stands on where it would hardly be seen.
    plate: Option<Rgb>,
}

impl Mark {
    /// The logo for a background. One that is not known is taken for paper.
    pub fn of(document: &Document, ground: Option<Rgb>) -> Option<Self> {
        if !document.has_logo() {
            return None;
        }
        let ground = ground.unwrap_or(WHITE);
        let logo = open(document, ground)?;
        let (w, h) = (f64::from(logo.width()), f64::from(logo.height()));
        let scale = (f64::from(PIXELS.0) / w).min(f64::from(PIXELS.1) / h).min(1.);
        Some(Self {
            href: logo.png_href(PIXELS.0, PIXELS.1)?.into(),
            size: ((w * scale).max(1.), (h * scale).max(1.)),
            plate: logo.plate(ground),
        })
    }

    /// One of a certain shape.
    #[cfg(test)]
    pub(crate) fn plain(href: &str, size: (f64, f64)) -> Self {
        Self { href: href.into(), size, plate: None }
    }

    /// Room left round it on a plate.
    fn edge(&self, height: f64) -> f64 {
        if self.plate.is_some() { height * 0.14 } else { 0. }
    }

    /// How large it comes out in a box, plate and all.
    pub(crate) fn fit(&self, width: f64, height: f64) -> (f64, f64) {
        let edge = self.edge(height);
        let (w, h) = self.size;
        let scale = ((width - 2. * edge) / w).min((height - 2. * edge) / h).max(0.);
        (w * scale + 2. * edge, h * scale + 2. * edge)
    }

    /// Draws it in a box, half way down and at one end or in the middle.
    pub(crate) fn draw(&self, room: Rect, at: Anchor) -> Vec<Item> {
        let (width, height) = self.fit(room.width, room.height);
        let x = match at {
            Anchor::Start => room.x,
            Anchor::Middle => room.x + (room.width - width) / 2.,
            Anchor::End => room.x + room.width - width,
        };
        let y = room.y + (room.height - height) / 2.;
        let edge = self.edge(room.height);
        let mut items = Vec::new();
        if let Some(plate) = self.plate {
            items.push(Item::rect(x, y, width, height, edge * 0.7, Paint::fill(plate)));
        }
        // A picture in a PDF gets three pixels to a unit, so it is drawn large and scaled
        // down, whatever the units of the page are.
        let scale = 3. * (width - 2. * edge) / self.size.0;
        let (w, h) = (self.size.0 / 3., self.size.1 / 3.);
        let image = Item::Image { at: Affine([w, 0., 0., h, 0., 0.]), href: self.href.clone(), opacity: 1. };
        items.push(Item::placed(Affine::place(x + edge, y + edge, scale), None, vec![image]));
        items
    }
}

/// Puts the logo in a strip of its own at the foot of a picture.
pub(crate) fn sign(drawing: &mut Drawing, document: &Document) {
    let Some(mark) = Mark::of(document, drawing.ground) else { return };
    let Rect { x, y, width, height } = drawing.view;
    // It keeps its share of the picture, however large that is.
    let high = ((width * height).sqrt() * 0.038).max(16.);
    let room = high * 0.55;
    let place = Rect { x: x + room, y: y + height, width: (width - 2. * room).min(high * 5.), height: high };
    let place = Rect { x: x + width - room - place.width, ..place };
    drawing.items.extend(mark.draw(place, Anchor::End));
    drawing.view.height += high + room;
}

/// The logo for the head of a web page that follows the reader's light or dark, and the
/// styles that go with it. Both are empty when there is none.
pub(crate) fn page(document: &Document, height: u32) -> (String, String) {
    if !document.has_logo() {
        return Default::default();
    }
    let sides = [("on-light", WHITE), ("on-dark", PAGE_DARK)].map(|(class, ground)| {
        let logo = open(document, ground)?;
        Some((class, logo.png_href(PAGE.0, PAGE.1)?, logo.plate(ground)))
    });
    let [Some(light), Some(dark)] = sides else { return Default::default() };
    let name = organisation(document);
    let says = if name.is_empty() { "Logo".to_owned() } else { escape(&name) };
    let mut style = format!(
        ".logo{{flex:none}}.logo img{{max-height:{height}px;max-width:{}px;width:auto;height:auto;border-radius:3px}}",
        height * 5
    );
    let mut image = |class: &str, href: &str, plate: Option<Rgb>| {
        if let Some([r, g, b]) = plate {
            let _ = write!(
                style,
                ".logo .{class}{{padding:{}px;background:#{r:02x}{g:02x}{b:02x};print-color-adjust:exact;-webkit-print-color-adjust:exact}}",
                (height / 8).max(3)
            );
        }
        format!("<img class=\"{class}\" alt=\"{says}\" src=\"{href}\">")
    };
    let mut images = image(light.0, &light.1, light.2);
    if (&light.1, light.2) != (&dark.1, dark.2) {
        images += &image(dark.0, &dark.1, dark.2);
        style += ".logo img{display:block}.logo .on-dark{display:none}\
            @media (prefers-color-scheme:dark){.logo .on-dark{display:block}.logo .on-light{display:none}}\
            @media print{.logo .on-dark{display:none}.logo .on-light{display:block}}";
    } else {
        style += ".logo img{display:block}";
    }
    (format!("<div class=\"logo\">{images}</div>"), style)
}

#[cfg(test)]
mod tests {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use nexmap_images::{Cancel, Source, take_in};
    use nexmap_model::{Logos, Picture, Projection};
    use nexmap_rack::schedules::Scope;

    use super::*;
    use crate::{
        diagram::{self, DiagramOptions},
        document,
        labels::{self, Fields, Job, JobOptions, LabelScope, Stock},
        pages::{self, Pages, PdfOptions},
        racks::{self, ElevationOptions},
        sheet::{Page, Paper},
        testing::office,
        viewer,
    };

    const LIGHT: &[u8] = include_bytes!("../../images/tests/pictures/kestrel-light.svg");
    const DARK: &[u8] = include_bytes!("../../images/tests/pictures/kestrel-dark.svg");
    const NAME: &str = "Kestrel <Harbour> Works";

    fn picture(bytes: &[u8]) -> Picture {
        let made = take_in(Source::Bytes(bytes.to_vec()), &Cancel::default()).unwrap();
        Picture { id: made.id.into(), href: made.href.into(), width: made.width, height: made.height }
    }

    fn with(light: Option<&[u8]>, dark: Option<&[u8]>) -> Document {
        let mut d = office();
        d.set_logos(&Logos { light: light.map(picture), dark: dark.map(picture), organisation: NAME.into() });
        d
    }

    fn images(items: &[Item], out: &mut Vec<Rc<str>>) {
        for item in items {
            match item {
                Item::Image { href, .. } => out.push(href.clone()),
                Item::Group(group) => images(&group.items, out),
                _ => {}
            }
        }
    }

    fn logos_on(drawing: &Drawing) -> usize {
        let mut out = Vec::new();
        images(&drawing.items, &mut out);
        out.len()
    }

    #[test]
    fn paper_takes_the_light_one_and_the_dark_takes_the_dark_one() {
        let both = with(Some(LIGHT), Some(DARK));
        let href = |d: &Document, ground| Mark::of(d, ground).unwrap();
        assert_eq!(href(&both, None), href(&with(Some(LIGHT), None), Some(WHITE)));
        let night = href(&both, Some([15; 3]));
        assert_eq!((night.href.clone(), night.plate), (href(&with(None, Some(DARK)), None).href, None));
        // One is enough, on a plate where it would be lost.
        let alone = href(&with(Some(LIGHT), None), Some([15; 3]));
        assert!(alone.plate.is_some_and(|p| lightness(p) > 0.8));
        assert!(Mark::of(&office(), None).is_none());
        // A damaged one is as good as none.
        let mut damaged = both.clone();
        let mut logos = damaged.logos();
        let href = "data:image/png;base64,AAAA";
        logos.light = Some(Picture { id: "sha256-00".into(), href: href.into(), width: 4, height: 4 });
        damaged.set_logos(&logos);
        assert!(Mark::of(&damaged, None).is_some());
    }

    #[test]
    fn it_keeps_its_proportions_and_stays_in_its_box() {
        for (light, ground) in [(true, WHITE), (true, [15; 3]), (false, WHITE)] {
            let d = if light { with(Some(LIGHT), None) } else { with(None, Some(DARK)) };
            let mark = Mark::of(&d, Some(ground)).unwrap();
            for (w, h) in [(120., 27.), (30., 90.), (4., 2.)] {
                let room = Rect { x: 50., y: 9., width: w, height: h };
                for item in mark.draw(room, Anchor::End) {
                    let b = item.bounds().unwrap();
                    assert!(b.x >= 49.99 && b.y >= 8.99);
                    assert!(b.x + b.width <= 50.01 + w && b.y + b.height <= 9.01 + h);
                    if matches!(item, Item::Group(_)) {
                        assert!((b.width / b.height - mark.size.0 / mark.size.1).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn a_picture_has_it_in_a_strip_under_the_drawing() {
        let (d, plain) = (with(Some(LIGHT), None), office());
        let options = DiagramOptions::default();
        let (signed, before) = (diagram::draw(&d, &options), diagram::draw(&plain, &options));
        assert_eq!((logos_on(&signed), logos_on(&before)), (1, 0));
        let foot = before.view.y + before.view.height;
        assert!(signed.items.last().unwrap().bounds().unwrap().y >= foot);
        assert!(signed.view.height > before.view.height && signed.view.width == before.view.width);
        let racks = |d| racks::elevation(d, Scope::All, &ElevationOptions::default());
        assert_eq!((logos_on(&racks(&d)), logos_on(&racks(&plain))), (1, 0));
    }

    #[test]
    fn every_page_has_it_once() {
        let d = with(Some(LIGHT), Some(DARK));
        for projection in [Projection::Flat, Projection::Blueprint] {
            for pages in [Pages::One, Pages::Areas, Pages::Sheets] {
                let options = DiagramOptions { projection: projection.clone(), ..Default::default() };
                let page = Page { paper: Paper::A4, landscape: true };
                let built = pages::build(&d, &options, &PdfOptions { page, pages });
                let counts: Vec<usize> = built.pages.iter().map(logos_on).collect();
                assert!(counts.iter().all(|n| *n == 1), "{projection:?} {pages:?} {counts:?}");
            }
        }
    }

    fn texts(items: &[Item], out: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Text(text) => out.push(text.text.clone()),
                Item::Group(group) => texts(&group.items, out),
                _ => {}
            }
        }
    }

    fn named(name: &str) -> Document {
        let mut d = with(Some(LIGHT), None);
        let mut logos = d.logos();
        logos.organisation = name.into();
        d.set_logos(&logos);
        d
    }

    #[test]
    fn a_title_block_has_the_whole_name_before_it_cuts_any() {
        let blueprint = DiagramOptions { projection: Projection::Blueprint, ..Default::default() };
        let under = |name: &str| {
            let mut all = Vec::new();
            texts(&diagram::draw(&named(name), &blueprint).items, &mut all);
            let bare = {
                let mut all = Vec::new();
                texts(&diagram::draw(&named("").without_logo(), &blueprint).items, &mut all);
                all
            };
            all.retain(|t| !bare.contains(t));
            all
        };
        let short = "Brimfold Cold Storage Ltd";
        let long = "Kestrel Harbour Works and Cold Storage Group";
        let longest = "The Kestrel Harbour Works, Cold Storage and Overland Transport Company of Tern A";
        assert_eq!([short.len(), long.len(), longest.len()], [25, 44, 80]);
        for name in ["Kestrel", short, long, longest] {
            assert_eq!(under(name).join(" "), name);
        }
        assert_eq!((under("Kestrel").len(), under(short).len()), (1, 2));
        // One long word is broken where it must be, and is whole too.
        let word = "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamten";
        assert_eq!(under(word).concat(), word);
        // Letters as wide as they come do not fit, and then it says so.
        let wide = "\u{5c71}".repeat(80);
        assert!(under(&wide).concat().ends_with('…') && under(&wide).len() == 3);
    }

    #[test]
    fn the_name_stands_at_the_foot_of_a_page_with_nothing_but_the_drawing() {
        let logo_only = named("");
        let mut name_only = named(NAME);
        name_only.set_logos(&Logos { organisation: NAME.into(), ..Logos::default() });
        for projection in [Projection::Flat, Projection::Blueprint] {
            let says = |d: &Document| {
                let options = DiagramOptions { projection: projection.clone(), ..Default::default() };
                let page = Page { paper: Paper::A4, landscape: true };
                let built = pages::build(d, &options, &PdfOptions { page, pages: Pages::One });
                built.pages.iter().all(|page| {
                    let mut all = Vec::new();
                    texts(&page.items, &mut all);
                    all.join(" ").contains(NAME)
                })
            };
            assert!(says(&named(NAME)) && says(&name_only) && !says(&logo_only), "{projection:?}");
        }
    }

    #[test]
    fn a_diagram_without_names_has_no_logo_in_a_package_either() {
        use std::io::Read as _;
        let d = with(Some(LIGHT), None);
        let files = |labels| {
            let options = crate::package::PackageOptions {
                diagram: DiagramOptions { labels, ..Default::default() },
                scale: 0.25,
                configs: false,
                ..Default::default()
            };
            let made = crate::package::handoff(&d, &options).unwrap();
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(made.bytes)).unwrap();
            let mut read = |name: &str| {
                let mut text = String::new();
                zip.by_name(name).unwrap().read_to_string(&mut text).unwrap();
                text
            };
            [read("diagram.svg"), read("project.nexmap"), read("documentation.md")]
        };
        let [drawing, project, _] = files(true);
        assert!(drawing.contains("data:image/png") && project.contains("data:image/"));
        let [drawing, project, words] = files(false);
        assert!(!drawing.contains("data:image/png"));
        // What names the gear anyway says whose it is, and the project is all of it.
        assert!(project.contains("data:image/") && words.contains("Kestrel"));
    }

    #[test]
    fn web_pages_carry_both_and_take_nothing_from_the_name() {
        let d = with(Some(LIGHT), Some(DARK));
        for export in
            [viewer::html(&d, &DiagramOptions::default()), document::html(&d, &DiagramOptions::default())]
        {
            let text = String::from_utf8(export.bytes).unwrap();
            assert_eq!(text.matches("<img ").count(), 2);
            assert!(text.contains("prefers-color-scheme:dark){.logo .on-dark{display:block}"));
            assert!(!text.contains("<Harbour>") && text.contains("Kestrel &lt;Harbour&gt; Works"));
            // As pixels, never as code. Only our own drawings are lines, and none of them is an <img>.
            for logo in text.split("<img ").skip(1) {
                let logo = logo.split('>').next().unwrap();
                assert!(logo.contains("data:image/png") && !logo.contains("svg"), "{logo:.80}");
            }
        }
        let text = |d: &Document| String::from_utf8(document::markdown(d, "2026-03-14").bytes).unwrap();
        assert!(text(&d).contains("Kestrel &lt;Harbour&gt; Works"));
        let bare = d.without_logo();
        assert_eq!(text(&bare), text(&office()));
        let page = |d| viewer::html(d, &DiagramOptions::default()).bytes;
        assert_eq!(page(&bare), page(&office()));
    }

    #[test]
    fn a_label_has_it_beside_the_text_or_says_that_there_is_no_room() {
        let d = with(Some(LIGHT), None);
        let logo = Mark::of(&d, None);
        let job = |kind, stock| {
            let items = labels::labels(&d, kind, &LabelScope::All, Fields::default(), false);
            Job::new(&items, JobOptions { logo: logo.clone(), ..JobOptions::new(stock) })
        };
        let sheet = job(labels::Kind::Cables, Stock::Sheet(labels::sheets()[0]));
        assert!(sheet.without_logo == 0 && logos_on(&sheet.page(0)) > 1);
        let mut narrow = labels::sheets()[0];
        narrow.width = 12.;
        let narrow = job(labels::Kind::Cables, Stock::Sheet(narrow));
        assert_eq!(logos_on(&narrow.page(0)), 0);
        assert!(narrow.notes().iter().any(|n| n.contains("no logo")));
    }

    #[test]
    fn a_photograph_goes_into_a_document_no_larger_than_it_is_shown() {
        let d = with(Some(LIGHT), None);
        let mark = Mark::of(&d, None).unwrap();
        assert!(mark.size.0 <= 900. && mark.size.1 <= 450.);
        assert!(STANDARD.decode(mark.href.split_once(',').unwrap().1).unwrap().starts_with(b"\x89PNG"));
    }
}

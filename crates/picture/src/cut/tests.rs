use super::*;
use crate::{Lying, lying};

/// A part of a picture that is so many times wider than high, by its edges as shares of its sides,
/// or turned about its own corner.
fn part_of(wide: f64, [x, y, width, height]: [f64; 4], turn: f64) -> Part {
    let (sin, cos) = turn.to_radians().sin_cos();
    let corner = |u: f64, v: f64| [x + u * cos - v / wide * sin, y / wide + u * sin + v / wide * cos];
    Part { corners: [corner(0., 0.), corner(width, 0.), corner(width, height), corner(0., height)] }
}

fn part(x: f64, y: f64, width: f64, height: f64, turn: f64) -> Part {
    part_of(4. / 3., [x, y, width, height], turn)
}

fn cut_text(svg: &str, part: &Part) -> (Made, Place, String) {
    let (made, place) = cut(svg.as_bytes(), None, part).unwrap().unwrap();
    let text = String::from_utf8_lossy(&made.bytes).into_owned();
    (made, place, text)
}

/// A plan of 400 by 300 with a wall that goes on over the edge, a title block to the right, and
/// one of everything that a PDF brings.
fn sheet() -> String {
    let dot = {
        let mut out = Vec::new();
        let picture = RgbaImage::from_fn(40, 40, |x, y| image::Rgba([x as u8 * 6, y as u8 * 6, 90, 255]));
        picture.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).unwrap();
        STANDARD.encode(out)
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 4000 3000">
<title>Harbour House, 12 Quay Street</title><desc>Drawn for Ada Example</desc>
<defs><clipPath id="round"><path d="M500 500 h1800 v900 h-1800 z"/></clipPath>
<linearGradient id="run" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="4000" y2="0"><stop offset="0" stop-color="#204080"/><stop offset="1" stop-color="#ffe0a0"/></linearGradient>
<radialGradient id="glow" gradientUnits="userSpaceOnUse" cx="1200" cy="2300" r="500"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#a33"/></radialGradient>
<pattern id="hatch" patternUnits="userSpaceOnUse" width="80" height="80" patternTransform="rotate(30)"><path d="M0 0 L80 80 M40 0 v80" stroke="#364" stroke-width="8" fill="none"/></pattern></defs>
<path fill="#fff" d="M0 0h4000v3000h-4000z"/>
<path fill="url(#run)" d="M200 200h3600v300h-3600z"/>
<path fill="#c96" fill-rule="evenodd" d="M300 600 C900 400 2500 400 3500 900 L3300 2000 L400 1900 z M900 900 h2400 v500 h-2400 z"/>
<g clip-path="url(#round)"><path fill="url(#hatch)" d="M0 0h4000v3000h-4000z"/><path fill="#111" d="M450 450h300v300h-300z M3100 700h50v50h-50z"/></g>
<path fill="url(#glow)" d="M900 2300 a300 300 0 1 0 600 0 a300 300 0 1 0 -600 0z"/>
<g opacity="0.5"><path fill="#06c" stroke="#024" stroke-width="30" d="M1700 1500 l900 900 l-1500 100z"/></g>
<path fill="none" stroke="#000" stroke-width="40" stroke-dasharray="120 60" d="M100 2700 L3900 2650"/>
<path fill="none" stroke="#a0a" stroke-width="24" stroke-linejoin="round" d="M600 1200 h2600 v1300 h-2600 z M3300 2500 h500"/>
<path fill="none" stroke="#0a0" stroke-width="20" d="M800 2800 C 1500 1500 2500 3500 3900 100"/>
<image x="1800" y="1700" width="800" height="800" href="data:image/png;base64,{dot}"/>
<path fill="#123" d="M3421 111 h77 v13 h-77z M3421 171 h77 v13 h-77z M1021 171 h77 v13 h-77z"/>
</svg>"##
    )
}

/// What of one picture is seen in the part, beside the cut one in its place.
fn compare(whole: &str, part: &Part, cut: &Made, place: &Place, off_most: f64) {
    let size = (400., 300.);
    let (wide, high) = part.size(size);
    let scale = 2.;
    let corner = moved(part.onto(size).unwrap(), [0., 0.]);
    let [a, b, ..] = part.corners;
    let turn = -(b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
    let (width, height) =
        ((place.width * wide * scale).round() as u32, (place.height * high * scale).round() as u32);
    let before = Lying {
        turn: if (turn / 90. - (turn / 90.).round()).abs() < 1e-6 {
            (turn / 90.).round() * 90.
        } else {
            turn
        },
        wide: size.0 * scale,
        x: (corner[0] - place.x * wide) * scale,
        y: (corner[1] - place.y * high) * scale,
        width,
        height,
    };
    let after = Lying { turn: 0., wide: f64::from(width), x: 0., y: 0., width, height };
    let before = lying::shapes(&open_svg(whole.as_bytes()).unwrap(), &before).unwrap();
    let after = lying::shapes(&open_svg(&cut.bytes).unwrap(), &after).unwrap();
    let mut wrong = 0;
    for (n, (a, b)) in before.rgba.chunks(4).zip(after.rgba.chunks(4)).enumerate() {
        let (x, y) = (n as u32 % width, n as u32 / width);
        if x < 2 || y < 2 || x + 3 > width || y + 3 > height {
            continue;
        }
        let off = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        wrong += usize::from(off > 40);
    }
    let part = wrong as f64 / f64::from(width * height);
    assert!(part <= off_most, "{:.3} % of the part looks different", part * 100.);
}

/// How far anything in a drawing reaches past its edges.
fn past(bytes: &[u8]) -> f32 {
    let tree = open_svg(bytes).unwrap();
    let (w, h) = (tree.size().width(), tree.size().height());
    fn furthest(group: &Group, (w, h): (f32, f32), most: &mut f32) {
        for node in group.children() {
            if let Node::Group(inner) = node {
                furthest(inner, (w, h), most);
                if let Some(clip) = inner.clip_path().filter(|_| inner.abs_transform().is_identity()) {
                    let area = clip.root().abs_bounding_box();
                    let area = area.transform(inner.abs_transform()).unwrap();
                    *most =
                        most.max(-area.left()).max(-area.top()).max(area.right() - w).max(area.bottom() - h);
                }
            }
            if let Node::Path(path) = node {
                for line in each_line(path.data()) {
                    for [x, y] in line.points().into_iter().map(|p| moved(path.abs_transform(), p)) {
                        let (x, y) = (x as f32, y as f32);
                        *most = most.max(-x).max(-y).max(x - w).max(y - h);
                    }
                }
            }
        }
    }
    let mut most = 0.;
    furthest(tree.root(), (w, h), &mut most);
    most
}

#[test]
fn a_part_of_a_drawing_looks_as_before_and_has_nothing_of_the_rest() {
    let whole = sheet();
    for part in [
        part(0.1, 0.1, 0.55, 0.6, 0.),
        part(0.3, 0.3, 0.2, 0.2, 0.),
        part(0., 0., 1., 1., 0.),
        // The other way round, as a floor that was turned.
        part(0.8, 0.9, 0.6, 0.7, 180.),
        part(0.9, 0.1, 0.8, 0.5, 90.),
    ] {
        let (made, place, text) = cut_text(&whole, &part);
        assert_eq!(made.kind, "image/svg+xml", "{part:?}");
        compare(&whole, &part, &made, &place, 0.002);
        // Half the width of the widest line.
        assert!(past(&made.bytes) <= 2.1, "{part:?} reaches {} further", past(&made.bytes));
        for word in ["Harbour", "Ada", "title", "desc", "id=\"round\"", "id=\"run\""] {
            assert!(!text.contains(word), "{word}");
        }
    }
    // The letters of the title block are written in one path with one that stays.
    let (_, _, all) = cut_text(&whole, &part(0., 0., 1., 1., 0.));
    let (_, _, left) = cut_text(&whole, &part(0.1, 0., 0.5, 0.6, 0.));
    assert_eq!(all.matches("l77 0").count(), 3);
    assert_eq!(left.matches("l77 0").count(), 1);
}

#[test]
fn a_part_that_lies_turned_comes_straight() {
    let whole = sheet();
    let part = part(0.4, 0.1, 0.4, 0.4, 20.);
    let (made, place, _) = cut_text(&whole, &part);
    assert_eq!(made.kind, "image/svg+xml");
    let all = [place.x, place.y, place.width - 1., place.height - 1.];
    assert!(all.iter().all(|n| n.abs() < 1e-5), "{place:?}");
    compare(&whole, &part, &made, &place, 0.006);
    assert!(past(&made.bytes) <= 2.1, "{}", past(&made.bytes));
}

#[test]
fn what_cannot_be_cut_becomes_a_picture_of_the_part() {
    let whole = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><defs><mask id="m"><rect width="200" height="100" fill="#fff"/></mask></defs>
<g mask="url(#m)"><rect width="100" height="100" fill="#f00"/><rect x="100" width="100" height="100" fill="#00f"/></g></svg>"##;
    let (made, place) = cut(whole.as_bytes(), None, &part_of(2., [0., 0., 0.4, 1.], 0.)).unwrap().unwrap();
    assert_eq!((made.kind, made.width, made.height), ("image/png", 3277., 4096.));
    assert!((place.width - 1.).abs() + (place.height - 1.).abs() + place.x.abs() + place.y.abs() < 1e-5);
    let picture = crate::unpack(&made.bytes, ImageFormat::Png).unwrap().into_rgba8();
    assert!(picture.pixels().all(|p| p.0[0] > 200 && p.0[2] < 40));
}

#[test]
fn pixels_outside_are_gone_and_the_others_stay_as_they_were() {
    let own = RgbaImage::from_fn(100, 80, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
    let mut bytes = Vec::new();
    own.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
    let (made, place) =
        cut(&bytes, Some(ImageFormat::Png), &part_of(1.25, [0.1, 0.25, 0.305, 0.5], 0.)).unwrap().unwrap();
    assert_eq!((made.width, made.height), (31., 40.));
    assert!((place.width - 31. / 30.5).abs() < 1e-5 && place.x.abs() < 1e-5, "{place:?}");
    let left = crate::unpack(&made.bytes, ImageFormat::Png).unwrap().into_rgba8();
    assert_eq!(left.get_pixel(0, 0).0, [10, 20, 7, 255]);
    assert_eq!(left.get_pixel(30, 39).0, [40, 59, 7, 255]);
    // Turned to the right by a quarter on the picture, so what was at its left is at the top.
    let (made, place) =
        cut(&bytes, Some(ImageFormat::Png), &part_of(1.25, [0.5, 0.25, 0.32, 0.25], 90.)).unwrap().unwrap();
    assert_eq!((made.width, made.height), (32., 20.));
    assert!((place.width - 1.).abs() < 1e-5 && place.y.abs() < 1e-5, "{place:?}");
    let left = crate::unpack(&made.bytes, ImageFormat::Png).unwrap().into_rgba8();
    assert_eq!((left.get_pixel(0, 0).0, left.get_pixel(31, 19).0), ([49, 20, 7, 255], [30, 51, 7, 255]));
    let (made, _) =
        cut(&bytes, Some(ImageFormat::Png), &part_of(1.25, [0.5, 0.1, 0.4, 0.4], 45.)).unwrap().unwrap();
    let left = crate::unpack(&made.bytes, ImageFormat::Png).unwrap().into_rgba8();
    assert_eq!((left.width(), left.height()), (40, 32));
    let middle = left.get_pixel(20, 16).0;
    // The corner is at 50 and 8, and the middle 20 along and 16 across from there.
    assert!(middle[0].abs_diff(53) < 3 && middle[1].abs_diff(33) < 3, "{middle:?}");
}

#[test]
fn a_part_beside_the_picture_is_nothing() {
    let whole = sheet();
    for beside in [
        part(1.2, 0., 0.5, 1., 0.),
        part(0.2, 0.2, 0., 1., 0.),
        Part { corners: [[f64::NAN; 2]; 4] },
        Part { corners: [[1e300; 2]; 4] },
    ] {
        assert_eq!(crate::cut(whole.as_bytes(), beside), Ok(None));
    }
    // All of it and more is all of it.
    let (made, place) = crate::cut(whole.as_bytes(), part(-1., -1., 4., 4., 0.)).unwrap().unwrap();
    assert_eq!((made.width, made.height), (400., 300.));
    assert!((place.x - 0.25).abs() < 1e-6 && (place.width - 0.25).abs() < 1e-6, "{place:?}");
    assert_eq!(crate::cut(sheet().as_bytes(), part(2., 2., 1., 1., 0.)), Ok(None));
    assert!(crate::cut(sheet().as_bytes(), part(0., 0., 0.5, 0.5, 0.)).unwrap().is_some());
}

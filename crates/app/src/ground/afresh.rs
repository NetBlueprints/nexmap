//! Plans for people outside, under which lies a picture made anew: plain pixels of what the floor
//! shows, on white. A drawing also holds what is covered, white or beside the page, and the names of
//! its layers. A picture from another program may say where and when it was taken. None of that is in
//! pixels that were drawn here.

use std::hash::{BuildHasher as _, RandomState};

use nexmap_ground::{picture, plans};
use nexmap_model::{Document, FloorPlan, MOST_PICTURES, Picture, PlanPicture};
use nexmap_picture::{Lying, Pixels};

/// The longest side in pixels. On A3 that is about 250 to an inch.
const LONGEST: f64 = 4096.;

/// The design with such pictures. A floor whose picture cannot be drawn has none. It takes a while.
pub fn flat(doc: &Document) -> Document {
    small_enough(doc, false)
}

/// The same for a safe copy: the pictures have another name each time.
pub fn afresh(doc: &Document) -> Document {
    small_enough(doc, true)
}

fn small_enough(doc: &Document, apart: bool) -> Document {
    let mut longest = LONGEST;
    loop {
        let out = drawn(doc, longest, apart);
        let size: usize = pictures(&out).map(|p| p.href.len()).sum();
        if size <= MOST_PICTURES || longest < 1024. {
            return out;
        }
        longest /= 2.;
    }
}

/// The pictures under the floors of a design, in their order.
pub fn pictures(doc: &Document) -> impl Iterator<Item = Picture> {
    doc.floor_plans.iter().filter_map(|p| doc.picture_or_drawing(&p.picture.as_ref()?.picture_id))
}

fn drawn(doc: &Document, longest: f64, apart: bool) -> Document {
    let mut out = doc.clone();
    for plan in doc.floor_plans.iter() {
        let Some(lies) = &plan.picture else { continue };
        let own = doc.picture_or_drawing(&lies.picture_id);
        if let Some(made) = own.and_then(|own| sheet(&own, plan, lies, longest, apart)) {
            out.add_picture(&made);
            out.floor_plans.update(plan.id.as_str(), |p| {
                p.picture = Some(PlanPicture {
                    scale: plan.width / f64::from(made.width),
                    strength: lies.strength,
                    unsure: lies.unsure,
                    ..PlanPicture::new(made.id.clone())
                });
            });
        } else {
            let _ = plans::remove_picture(&mut out, &plan.id);
        }
    }
    out
}

/// All of the sheet with what is seen of its picture.
fn sheet(own: &Picture, plan: &FloorPlan, lies: &PlanPicture, longest: f64, apart: bool) -> Option<Picture> {
    let bytes = nexmap_picture::embedded(&own.href).filter(|_| picture::is_sound(own))?;
    let mut sharp = longest / plan.width.max(plan.height);
    if !own.href.starts_with("data:image/svg") {
        // More pixels than it has would show nothing more.
        sharp = sharp.min(1. / lies.scale);
    }
    let side = |n: f64| (n * sharp).round().max(1.) as u32;
    let lying = Lying {
        turn: lies.turn.unwrap_or_default(),
        wide: f64::from(own.width) * lies.scale * sharp,
        x: lies.x * sharp,
        y: lies.y * sharp,
        width: side(plan.width),
        height: side(plan.height),
    };
    let mut pixels = nexmap_picture::to_lie(&bytes, lying).ok()?;
    on_white(&mut pixels);
    if apart {
        unlike(&mut pixels);
    }
    let made = nexmap_picture::read(&pixels.to_png()?).ok()?;
    picture::keep(&made.href, made.width, made.height)
}

/// Nothing is clear any more, so there is no colour left that nobody sees.
fn on_white(pixels: &mut Pixels) {
    for pixel in pixels.rgba.as_chunks_mut::<4>().0 {
        let [.., solid] = *pixel;
        let over =
            |c: u8| ((u32::from(c) * u32::from(solid) + 255 * (255 - u32::from(solid)) + 127) / 255) as u8;
        *pixel = [over(pixel[0]), over(pixel[1]), over(pixel[2]), 255];
    }
}

/// Changes some pixels by less than an eye sees. A picture is named by what is in it, so without
/// this the same page would have the same name in every copy.
fn unlike(pixels: &mut Pixels) {
    let secret = RandomState::new();
    let all = pixels.rgba.as_chunks_mut::<4>().0;
    for i in 0..all.len() / 500 + 16 {
        let drawn = secret.hash_one(i) as usize;
        let at = drawn % all.len().max(1);
        if let Some(part) = all.get_mut(at).and_then(|pixel| pixel.get_mut(drawn / 7 % 3)) {
            *part = if *part > 127 { *part - 2 } else { *part + 2 };
        }
    }
}

#[cfg(test)]
mod tests {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use nexmap_model::{Id, Rect};

    use super::*;

    fn floor(file: &[u8]) -> (Document, Id) {
        let read = nexmap_picture::read(file).unwrap();
        over(&picture::keep(&read.href, read.width, read.height).unwrap())
    }

    fn over(picture: &Picture) -> (Document, Id) {
        let mut doc = Document::new("Plan");
        let plan = plans::begin_over(&mut doc, picture).unwrap();
        (doc, plan)
    }

    fn open(picture: &Picture) -> (Vec<u8>, Pixels) {
        let bytes = nexmap_picture::embedded(&picture.href).unwrap();
        let all = nexmap_picture::to_draw(&bytes, nexmap_picture::Use::Screen, 100_000_000).unwrap();
        (bytes, all)
    }

    /// Whether some pixel is about this colour.
    fn has(pixels: &Pixels, colour: [u8; 3]) -> bool {
        let near = |p: &[u8; 4]| p.iter().zip(colour).all(|(a, b)| a.abs_diff(b) < 24);
        pixels.rgba.as_chunks::<4>().0.iter().any(near)
    }

    const RED: [u8; 3] = [200, 0, 0];
    const GREEN: [u8; 3] = [0, 160, 0];

    #[test]
    fn a_drawing_becomes_what_is_seen_of_it() {
        let page = br##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">
            <rect width="300" height="200" fill="none" stroke="#000"/>
            <g id="Tenant list"><rect x="20" y="20" width="90" height="9" fill="#c80000"/></g>
            <rect x="10" y="10" width="190" height="30" fill="#00a000"/>
            <rect x="20" y="60" width="90" height="9" fill="#c80000" opacity="0"/>
            <rect x="900" y="90" width="90" height="9" fill="#c80000"/></svg>"##;
        let (mut doc, plan) = floor(page);
        for part in [1., 0.7] {
            let own = doc.floor_plans.get(plan.as_str()).unwrap();
            let (width, height) = (own.width * part, own.height * part);
            plans::crop(&mut doc, &plan, Rect { x: 0., y: 0., width, height }).unwrap();
            let copy = afresh(&doc);
            let made = pictures(&copy).next().unwrap();
            let (bytes, pixels) = open(&made);
            assert!(has(&pixels, GREEN) && !has(&pixels, RED));
            assert!(!String::from_utf8_lossy(&bytes).contains("Tenant"));
            assert_eq!(made.width.max(made.height), 4096);
            let (own, lies) =
                copy.floor_plans.get(plan.as_str()).map(|p| (p, p.picture.clone().unwrap())).unwrap();
            assert!((f64::from(made.height) * lies.scale - own.height).abs() < 2. * lies.scale);
            assert!(!own.hides_some((made.width.into(), made.height.into())));
            // The next copy cannot be told to be of the same floor by the name of its picture.
            assert_ne!(pictures(&afresh(&doc)).next().unwrap().id, made.id);
            // An ordinary export is the same file each time.
            let twice = [flat(&doc), flat(&doc)].map(|d| pictures(&d).next().unwrap().id);
            assert_eq!(twice[0], twice[1]);
        }
    }

    /// As another program may write it: with a note in it, and red under what is clear.
    #[test]
    fn a_picture_keeps_nothing_but_its_pixels() {
        let side = 64u32;
        let mut rgba = Vec::new();
        for i in 0..side * side {
            rgba.extend(if i % side < 32 { [200, 0, 0, 0] } else { [0, 160, 0, 255] });
        }
        let mut png = Pixels { width: side, height: side, rgba }.to_png().unwrap();
        let end = png.len() - 12;
        // A text block. What reads it here does not mind the check sum that it lacks.
        let note = b"Comment\0Taken at Harbour House";
        let mut block = (note.len() as u32).to_be_bytes().to_vec();
        block.extend(b"tEXt");
        block.extend(note);
        block.extend(crc(&block[4..]).to_be_bytes());
        png.splice(end..end, block);
        let href = format!("data:image/png;base64,{}", STANDARD.encode(&png));
        let (doc, _) = over(&picture::keep(&href, side.into(), side.into()).unwrap());
        let made = pictures(&afresh(&doc)).next().unwrap();
        let (bytes, pixels) = open(&made);
        assert!(!String::from_utf8_lossy(&bytes).contains("Harbour"));
        assert_eq!((pixels.width, pixels.height), (side, side));
        assert!(has(&pixels, GREEN) && has(&pixels, [255; 3]));
        assert!(pixels.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255 && !(p[0] > 180 && p[1] < 60)));
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |crc, byte| {
            (0..8)
                .fold(crc ^ u32::from(*byte), |crc, _| crc >> 1 ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1)))
        })
    }
}

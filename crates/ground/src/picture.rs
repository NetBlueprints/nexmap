//! The picture under a plan. It is kept among the pictures of the design, and named by what
//! is in it, so that the same one under two plans is there once, moving things never copies
//! it, and it goes from the file with the last plan that shows it.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_model::{Picture, is_embedded_image};
use sha2::{Digest as _, Sha256};

/// Makes an entry of a picture that `nexmap-picture` has drawn anew. `None` when it is not
/// a picture with a size, held whole in its address.
pub fn keep(href: &str, width: f64, height: f64) -> Option<Picture> {
    let side = |n: f64| (n >= 1. && n <= f64::from(u32::MAX)).then(|| n.round() as u32);
    Some(Picture {
        id: name(href)?.as_str().into(),
        href: href.into(),
        width: side(width)?,
        height: side(height)?,
    })
}

/// Whether a picture is what its name says. Nothing else is shown, as a file may come from
/// anyone.
pub fn is_sound(picture: &Picture) -> bool {
    name(&picture.href).as_deref() == Some(picture.id.as_str())
}

fn name(href: &str) -> Option<String> {
    if !is_embedded_image(href) {
        return None;
    }
    let (about, text) = href.split_once(',')?;
    let bytes = about.ends_with(";base64").then(|| STANDARD.decode(text).ok())??;
    let hash = Sha256::digest(bytes);
    Some(hash.iter().fold("sha256-".to_owned(), |id, byte| id + &format!("{byte:02x}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_named_by_what_is_in_it() {
        let one = keep("data:image/png;base64,QUFB", 40., 10.4).unwrap();
        assert_eq!((one.width, one.height), (40, 10));
        assert_eq!(
            one.id.as_str(),
            "sha256-cb1ad2119d8fafb69566510ee712661f9f14b83385006ef92aec47f523a38358"
        );
        assert!(is_sound(&one) && !is_sound(&Picture { href: "data:image/png;base64,QUFC".into(), ..one }));
        for no in [
            "https://example.net/a.png",
            "data:image/png,AAA",
            "data:image/png;base64,%%",
            "data:text/html;base64,QUFB",
        ] {
            assert!(keep(no, 4., 4.).is_none(), "{no}");
        }
        assert!(keep("data:image/png;base64,QUFB", 0., f64::NAN).is_none());
    }
}

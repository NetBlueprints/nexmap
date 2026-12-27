//! What a GIF holds, found out without unpacking any of it.

pub(crate) struct Contents {
    /// It has a second frame.
    pub moves: bool,
    /// The first frame lies within the picture, as its size says.
    pub fits: bool,
}

/// `None` when there is no frame.
pub(crate) fn contents(bytes: &[u8]) -> Option<Contents> {
    let short = |at: usize| Some(u32::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let table = |flags: u8| if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let (width, height) = (short(6)?, short(8)?);
    let mut at = 13 + table(*bytes.get(10)?);
    let mut first: Option<bool> = None;
    loop {
        match bytes.get(at) {
            Some(0x21) => at += 2,
            Some(0x2c) => {
                if let Some(fits) = first {
                    return Some(Contents { moves: true, fits });
                }
                first = Some(
                    short(at + 1)? + short(at + 5)? <= width && short(at + 3)? + short(at + 7)? <= height,
                );
                // The colours of its own, and the size of its codes.
                at += 11 + table(*bytes.get(at + 9)?);
            }
            _ => return first.map(|fits| Contents { moves: false, fits }),
        }
        // Both go on in blocks, each with its length ahead of it.
        loop {
            let Some(&length) = bytes.get(at) else {
                return first.map(|fits| Contents { moves: false, fits });
            };
            at += 1 + usize::from(length);
            if length == 0 {
                break;
            }
        }
    }
}

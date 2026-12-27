//! Bitmaps, as Windows has them on its clipboard after a screenshot, with the start of a BMP file
//! put before them. Of the many kinds of BMP only these are read: 24 or 32 bits for each pixel,
//! not packed. The size is known, and that all of the pixels are there, before any memory is asked
//! for.

/// What comes before the bitmap itself in a file.
const FILE: usize = 14;

/// Whether this begins as a BMP does.
pub fn is_bitmap(bytes: &[u8]) -> bool {
    bytes.starts_with(b"BM")
}

/// Why one is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBitmap {
    /// It may be a good BMP, of a kind that is not read here.
    OtherKind,
    /// It makes no sense, or some of it is missing.
    Damaged,
}

/// Where a colour is in a pixel, and its largest value there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    shift: u32,
    most: u32,
}

impl Part {
    /// `None` for one that is in several pieces.
    fn of(mask: u32) -> Option<Self> {
        let shift = mask.trailing_zeros().min(31);
        let most = mask >> shift;
        (most & most.wrapping_add(1) == 0).then_some(Self { shift, most })
    }

    fn of_pixel(self, pixel: u32) -> u8 {
        let value = u64::from(pixel >> self.shift & self.most);
        (value * 255).checked_div(self.most.into()).unwrap_or(0) as u8
    }
}

/// A bitmap whose header has been read.
#[derive(Clone, Copy, Debug)]
pub struct Bitmap<'a> {
    pub width: u32,
    pub height: u32,
    /// The first line is the top one. Most have the bottom one first.
    from_top: bool,
    /// Bytes for each pixel.
    deep: usize,
    /// Bytes from one line to the next.
    line: usize,
    colours: [Part; 3],
    clear: Option<Part>,
    pixels: &'a [u8],
}

impl<'a> Bitmap<'a> {
    /// Reads the header, and finds the pixels.
    pub fn read(bytes: &'a [u8]) -> Result<Self, NoBitmap> {
        let number = |at: usize| {
            let four = bytes.get(FILE + at..FILE + at + 4).ok_or(NoBitmap::Damaged)?;
            Ok(u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
        };
        if !is_bitmap(bytes) {
            return Err(NoBitmap::Damaged);
        }
        let header = number(0)? as usize;
        match header {
            // Those of OS/2.
            12 | 16 | 64 => return Err(NoBitmap::OtherKind),
            40 | 52 | 56 | 108 | 124 => {}
            _ => return Err(NoBitmap::Damaged),
        }
        let (width, height) = (number(4)? as i32, number(8)? as i32);
        let (bits, packing) = (number(12)? >> 16, number(16)?);
        const PLAIN: u32 = 0;
        const FIELDS: u32 = 3;
        const FIELDS_AND_ALPHA: u32 = 6;
        let deep = match (bits, packing) {
            (24, PLAIN) => 3,
            (32, PLAIN | FIELDS | FIELDS_AND_ALPHA) => 4,
            _ => return Err(NoBitmap::OtherKind),
        };
        if width <= 0 || height == 0 || height == i32::MIN {
            return Err(NoBitmap::Damaged);
        }

        let mut start = FILE + header;
        let mut masks = [0x00ff_0000, 0xff00, 0xff, 0xff00_0000];
        if packing != PLAIN {
            // They follow the short header, and are part of the longer ones.
            masks = [number(40)?, number(44)?, number(48)?, 0];
            if packing == FIELDS_AND_ALPHA || header >= 56 {
                masks[3] = number(52)?;
            }
            if header < 52 {
                start += if packing == FIELDS { 12 } else { 16 };
            }
        }
        let part = |mask| Part::of(mask).ok_or(NoBitmap::Damaged);
        let colours = [part(masks[0])?, part(masks[1])?, part(masks[2])?];
        let clear = if deep == 4 && masks[3] != 0 { Some(part(masks[3])?) } else { None };
        if colours.iter().all(|part| part.most == 0) {
            return Err(NoBitmap::Damaged);
        }
        // Colours for a screen that has only a few may be there too.
        let few = number(32)? as usize;
        if few > 256 {
            return Err(NoBitmap::Damaged);
        }
        start += few * 4;

        let line = (u64::from(width.unsigned_abs()) * deep as u64).next_multiple_of(4);
        let all = line.checked_mul(height.unsigned_abs().into()).and_then(|all| usize::try_from(all).ok());
        let all = all.ok_or(NoBitmap::Damaged)?;
        let mut pixels = bytes.get(start..).unwrap_or_default();
        // Windows itself repeats the masks after a longer header, and others do not.
        if packing != PLAIN && header >= 52 && pixels.len() >= all.saturating_add(12) {
            let masks = &bytes[FILE + 40..FILE + 52];
            pixels = pixels.strip_prefix(masks).unwrap_or(pixels);
        }
        let pixels = pixels.get(..all).ok_or(NoBitmap::Damaged)?;
        Ok(Self {
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
            from_top: height < 0,
            deep,
            line: line as usize,
            colours,
            clear,
            pixels,
        })
    }

    /// Red, green, blue and how solid it is, for each pixel from the top left. Look first whether
    /// there may be so many.
    pub fn rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width as usize * self.height as usize * 4);
        let mut seen = false;
        let mut take = |line: &[u8]| {
            for pixel in line[..self.width as usize * self.deep].chunks_exact(self.deep) {
                let pixel = pixel.iter().rev().fold(0, |all, byte| all << 8 | u32::from(*byte));
                let clear = self.clear.map_or(255, |part| part.of_pixel(pixel));
                seen |= clear > 0;
                out.extend(self.colours.map(|part| part.of_pixel(pixel)));
                out.push(clear);
            }
        };
        let lines = self.pixels.chunks_exact(self.line);
        if self.from_top {
            lines.for_each(&mut take)
        } else {
            lines.rev().for_each(&mut take)
        }
        if !seen {
            // Many programs leave this at zero, and mean a solid picture.
            out.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Bitmap, NoBitmap, is_bitmap};

    /// Two by two: red and green over blue and half clear white.
    const SEEN: [[u8; 4]; 4] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 128]];

    struct Kind {
        header: u32,
        height: i32,
        bits: u16,
        packing: u32,
        /// Where red, green, blue and alpha are.
        masks: [u32; 4],
        /// Written once more after a long header.
        repeated: bool,
        /// Alpha is written as zero.
        left_out: bool,
    }

    const PLAIN: Kind = Kind {
        header: 40,
        height: 2,
        bits: 32,
        packing: 0,
        masks: [0xff_0000, 0xff00, 0xff, 0xff00_0000],
        repeated: false,
        left_out: false,
    };

    fn made(kind: &Kind) -> Vec<u8> {
        let mut out = b"BM".to_vec();
        out.extend([0; 12]);
        let mut header = Vec::new();
        for n in [kind.header, 2, kind.height as u32] {
            header.extend(n.to_le_bytes());
        }
        header.extend(1u16.to_le_bytes());
        header.extend(kind.bits.to_le_bytes());
        header.extend(kind.packing.to_le_bytes());
        header.resize(40, 0);
        let masks: Vec<u8> = kind.masks.iter().flat_map(|mask| mask.to_le_bytes()).collect();
        if kind.packing != 0 {
            header.extend(match (kind.header, kind.packing) {
                (40, 3) => &masks[..12],
                _ => &masks[..],
            });
        }
        if kind.header > 40 {
            header.resize(kind.header as usize, 0);
        }
        if kind.repeated {
            header.extend(&masks[..12]);
        }
        out.extend(header);
        let start = out.len();
        let lines = if kind.height < 0 { [0, 1] } else { [1, 0] };
        for line in lines {
            for pixel in &SEEN[line * 2..line * 2 + 2] {
                let mut value = 0u32;
                for (part, mask) in pixel.iter().zip(kind.masks) {
                    let part = if kind.left_out && mask == kind.masks[3] { 0 } else { u64::from(*part) };
                    let most = u64::from(mask >> mask.trailing_zeros().min(31));
                    value |= ((part * most / 255) as u32) << mask.trailing_zeros().min(31) & mask;
                }
                out.extend(&value.to_le_bytes()[..usize::from(kind.bits / 8)]);
            }
            out.resize(start + (out.len() - start).next_multiple_of(4), 0);
        }
        out
    }

    fn seen(kind: &Kind) -> Vec<[u8; 4]> {
        let bytes = made(kind);
        let bitmap = Bitmap::read(&bytes).unwrap();
        assert_eq!((bitmap.width, bitmap.height), (2, 2));
        bitmap.rgba().as_chunks().0.to_vec()
    }

    fn solid() -> Vec<[u8; 4]> {
        SEEN.iter().map(|[r, g, b, _]| [*r, *g, *b, 255]).collect()
    }

    #[test]
    fn each_kind_gives_the_same_picture() {
        for height in [2, -2] {
            assert_eq!(seen(&Kind { height, ..PLAIN }), SEEN);
            assert_eq!(seen(&Kind { height, left_out: true, ..PLAIN }), solid(), "zero means nothing");
            assert_eq!(
                seen(&Kind { height, bits: 24, masks: [0xff_0000, 0xff00, 0xff, 0], ..PLAIN }),
                solid()
            );
            // A screenshot of Windows: the masks follow, and nothing is said of alpha.
            let fields = Kind { height, packing: 3, ..PLAIN };
            assert_eq!(seen(&Kind { left_out: true, ..fields }), solid());
            assert_eq!(seen(&fields), solid(), "what is in the fourth byte is not said to be alpha");
            for header in [56, 108, 124] {
                for repeated in [false, true] {
                    assert_eq!(seen(&Kind { header, repeated, ..fields }), SEEN, "{header} {repeated}");
                }
            }
        }
        // Red and blue the other way about, and ten bits for each colour.
        let turned = [0xff, 0xff00, 0xff_0000, 0xff00_0000];
        assert_eq!(seen(&Kind { packing: 6, masks: turned, ..PLAIN }), SEEN);
        let deep = [0x3ff0_0000, 0xf_fc00, 0x3ff, 0];
        assert_eq!(seen(&Kind { packing: 3, masks: deep, ..PLAIN }), solid());
    }

    #[test]
    fn what_is_broken_is_told_from_what_is_another_kind() {
        let good = made(&PLAIN);
        assert!(is_bitmap(&good) && !is_bitmap(b"PNG") && Bitmap::read(&good).is_ok());
        // Clipboards give a few bytes too many.
        assert!(Bitmap::read(&[&good[..], &[0; 9]].concat()).is_ok());
        for end in 0..good.len() {
            assert_eq!(Bitmap::read(&good[..end]).unwrap_err(), NoBitmap::Damaged, "{end}");
        }
        let with = |at: usize, value: u32| {
            let mut bytes = good.clone();
            bytes[14 + at..18 + at].copy_from_slice(&value.to_le_bytes());
            Bitmap::read(&bytes).map(|_| ()).unwrap_err()
        };
        for (at, value) in [
            (0, 0),
            (0, 41 << 20),
            (4, 0),
            (4, u32::MAX),
            (4, i32::MAX as u32),
            (8, 0),
            (8, i32::MIN as u32),
            (8, i32::MAX as u32),
            (32, 257),
            (32, u32::MAX),
        ] {
            assert_eq!(with(at, value), NoBitmap::Damaged, "{at} {value}");
        }
        for (at, value) in [(0, 12), (12, 8 << 16), (12, 16 << 16), (16, 1), (16, 4), (16, 5)] {
            assert_eq!(with(at, value), NoBitmap::OtherKind, "{at} {value}");
        }
        // Whatever a header says, there is an answer.
        for at in 14..58 {
            for byte in [0, 1, 0x7f, 0x80, 0xff] {
                let mut bytes = made(&Kind { packing: 3, ..PLAIN });
                bytes[at] = byte;
                if let Ok(bitmap) = Bitmap::read(&bytes) {
                    assert_eq!(bitmap.rgba().len(), (bitmap.width * bitmap.height * 4) as usize);
                }
            }
        }
        // A colour in two pieces, and no colours at all.
        for masks in [[0xff_00ff, 0xff00, 0xff, 0], [0, 0, 0, 0]] {
            let bytes = made(&Kind { packing: 3, masks, ..PLAIN });
            assert_eq!(Bitmap::read(&bytes).unwrap_err(), NoBitmap::Damaged);
        }
    }
}

//! The stock labels come on: real sheet layouts in millimetres, tape widths, and
//! a sheet someone measured.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetSize {
    #[default]
    A4,
    Letter,
}

impl SheetSize {
    pub fn millimetres(self) -> (f64, f64) {
        match self {
            Self::A4 => (210., 297.),
            Self::Letter => (215.9, 279.4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub id: &'static str,
    pub name: &'static str,
    /// Size of a label and how many a sheet holds.
    pub note: &'static str,
    pub page: SheetSize,
    pub columns: usize,
    pub rows: usize,
    pub width: f64,
    pub height: f64,
    /// Page edge to the first label.
    pub left: f64,
    pub top: f64,
    /// From one label to the same edge of the next.
    pub pitch_x: f64,
    pub pitch_y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tape {
    pub id: &'static str,
    pub name: &'static str,
    /// The width of the tape is the height of the label.
    pub width: f64,
    /// The strip along each edge that tape printers cannot reach.
    pub edge: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stock {
    Sheet(Sheet),
    Tape(Tape),
}

#[allow(clippy::too_many_arguments)]
const fn sheet(
    id: &'static str,
    name: &'static str,
    page: SheetSize,
    (columns, rows): (usize, usize),
    (width, height): (f64, f64),
    (left, top): (f64, f64),
    (pitch_x, pitch_y): (f64, f64),
    note: &'static str,
) -> Sheet {
    Sheet { id, name, note, page, columns, rows, width, height, left, top, pitch_x, pitch_y }
}

const IN: f64 = 25.4;

/// Sheets as laid out on the makers' own templates.
static SHEETS: [Sheet; 7] = [
    sheet(
        "L7651",
        "Avery L7651",
        SheetSize::A4,
        (5, 13),
        (38.1, 21.2),
        (4.75, 10.7),
        (40.6, 21.2),
        "38.1 × 21.2 mm, 65 a sheet",
    ),
    sheet(
        "L7160",
        "Avery L7160",
        SheetSize::A4,
        (3, 7),
        (63.5, 38.1),
        (7.21, 15.15),
        (66.04, 38.1),
        "63.5 × 38.1 mm, 21 a sheet",
    ),
    sheet(
        "L7159",
        "Avery L7159",
        SheetSize::A4,
        (3, 8),
        (63.5, 33.9),
        (7.21, 12.9),
        (66.04, 33.9),
        "63.5 × 33.9 mm, 24 a sheet",
    ),
    sheet(
        "L4731",
        "Avery L4731",
        SheetSize::A4,
        (7, 27),
        (25.4, 10.),
        (8.6, 13.5),
        (27.9, 10.),
        "25.4 × 10 mm, 189 a sheet",
    ),
    sheet(
        "5160",
        "Avery 5160",
        SheetSize::Letter,
        (3, 10),
        (2.625 * IN, IN),
        (0.1875 * IN, 0.5 * IN),
        (2.75 * IN, IN),
        "2⅝ × 1 in, 30 a sheet",
    ),
    sheet(
        "5163",
        "Avery 5163",
        SheetSize::Letter,
        (2, 5),
        (4. * IN, 2. * IN),
        (0.15625 * IN, 0.5 * IN),
        (4.1875 * IN, 2. * IN),
        "4 × 2 in, 10 a sheet",
    ),
    sheet(
        "5167",
        "Avery 5167",
        SheetSize::Letter,
        (4, 20),
        (1.75 * IN, 0.5 * IN),
        (0.3 * IN, 0.5 * IN),
        (2.05 * IN, 0.5 * IN),
        "1¾ × ½ in, 80 a sheet",
    ),
];

static TAPES: [Tape; 4] = [
    Tape { id: "tape9", name: "9 mm tape", width: 9., edge: 1. },
    Tape { id: "tape12", name: "12 mm tape", width: 12., edge: 1. },
    Tape { id: "tape18", name: "18 mm tape", width: 18., edge: 1.2 },
    Tape { id: "tape24", name: "24 mm tape", width: 24., edge: 3. },
];

pub fn sheets() -> &'static [Sheet] {
    &SHEETS
}

pub fn tapes() -> &'static [Tape] {
    &TAPES
}

/// A sheet someone measured. It has gaps rather than pitches, as that is what a
/// ruler shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomSheet {
    pub page: SheetSize,
    pub columns: usize,
    pub rows: usize,
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
    pub gap_x: f64,
    pub gap_y: f64,
}

impl Default for CustomSheet {
    fn default() -> Self {
        Self {
            page: SheetSize::A4,
            columns: 3,
            rows: 8,
            width: 64.,
            height: 34.,
            left: 7.,
            top: 12.5,
            gap_x: 2.,
            gap_y: 0.,
        }
    }
}

impl CustomSheet {
    /// A usable sheet, with every number brought into range.
    pub fn sheet(self) -> Sheet {
        let d = Self::default();
        let within =
            |n: f64, low: f64, high: f64, or: f64| if n.is_finite() { n.clamp(low, high) } else { or };
        let (width, height) =
            (within(self.width, 8., 210., d.width), within(self.height, 5., 290., d.height));
        Sheet {
            id: "custom",
            name: "My own sheet",
            note: "",
            page: self.page,
            columns: self.columns.clamp(1, 20),
            rows: self.rows.clamp(1, 60),
            width,
            height,
            left: within(self.left, 0., 100., d.left),
            top: within(self.top, 0., 100., d.top),
            pitch_x: width + within(self.gap_x, 0., 50., d.gap_x),
            pitch_y: height + within(self.gap_y, 0., 50., d.gap_y),
        }
    }
}

impl Sheet {
    /// Why the labels cannot be where the sheet says, if they run off the page.
    pub fn problem(&self) -> Option<String> {
        let (width, height) = self.page.millimetres();
        let right = self.left + (self.columns as f64 - 1.) * self.pitch_x + self.width - width;
        let bottom = self.top + (self.rows as f64 - 1.) * self.pitch_y + self.height - height;
        let over = |by: f64| format!("{:.1} mm", (by * 10.).ceil() / 10.);
        if right > 0.05 {
            Some(format!("These labels run {} past the right edge of the page.", over(right)))
        } else if bottom > 0.05 {
            Some(format!("These labels run {} past the bottom of the page.", over(bottom)))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sheet_fits_its_page_and_is_centred() {
        for s in sheets() {
            assert_eq!(s.problem(), None, "{}", s.id);
            let (w, h) = s.page.millimetres();
            let right = w - (s.left + (s.columns as f64 - 1.) * s.pitch_x + s.width);
            let bottom = h - (s.top + (s.rows as f64 - 1.) * s.pitch_y + s.height);
            assert!((right - s.left).abs() < 0.6 && (bottom - s.top).abs() < 0.6, "{}", s.id);
            assert!(s.pitch_x >= s.width && s.pitch_y >= s.height);
        }
    }

    #[test]
    fn a_measured_sheet_is_kept_in_range_and_says_when_it_runs_off() {
        let odd =
            CustomSheet { columns: 1_000_000_000, rows: 0, width: f64::NAN, ..Default::default() }.sheet();
        assert_eq!((odd.columns, odd.rows, odd.width), (20, 1, 64.));
        assert_eq!(CustomSheet::default().sheet().problem(), None);
        let wide = CustomSheet { columns: 4, ..Default::default() }.sheet();
        assert!(wide.problem().unwrap().contains("past the right edge"));
    }
}

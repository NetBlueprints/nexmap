//! Rows as they come out of a spreadsheet: their cells, and what the headings say of them.

use std::sync::LazyLock;

use regex::Regex;

use super::{NAMES, plain};

/// "2", "2.00", "2x", "x2" or "2 pcs", alone in a cell.
static COUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:qty[:\s]*|[x×]\s*)?(\d{1,4})(?:[.,]0{1,2})?\s*(?:x|×|pcs?\.?|units?|ea\.?)?$")
        .expect("the pattern is valid")
});

/// How many, when a cell says nothing else.
pub(super) fn count(cell: &str) -> Option<usize> {
    COUNT.captures(cell)?[1].parse().ok()
}

pub(super) struct Row {
    pub sep: char,
    pub cells: Vec<String>,
    /// A cell was in quotes, so this is surely a row and no sentence with a comma.
    pub quoted: bool,
}

/// The cells of a line, by the first of tab, bar, semicolon and comma that parts it.
pub(super) fn split(line: &str) -> Option<Row> {
    ['\t', '|', ';', ','].into_iter().map(|sep| cut(line, sep)).find(|row| row.cells.len() > 1 || row.quoted)
}

fn cut(line: &str, sep: char) -> Row {
    let mut row = Row { sep, cells: Vec::new(), quoted: false };
    // A bar also stands at both ends.
    let mut rest = match sep {
        '|' => line.trim().trim_start_matches('|').trim_end_matches('|'),
        _ => line,
    };
    loop {
        let blank = |c: char| c.is_whitespace() && c != sep;
        rest = rest.trim_start_matches(blank);
        let (cell, end) = match in_quotes(rest, sep).or_else(|| named(rest, sep)) {
            Some((cell, end)) => {
                row.quoted |= rest.starts_with('"');
                (cell, end)
            }
            None => {
                let end = rest.find(sep).unwrap_or(rest.len());
                (rest[..end].trim_end().to_owned(), end)
            }
        };
        row.cells.push(cell);
        rest = rest[end..].trim_start_matches(blank);
        match rest.strip_prefix(sep) {
            Some(more) => rest = more,
            None => return row,
        }
    }
}

/// Whether a cell can end here.
fn ends(rest: &str, sep: char) -> bool {
    let rest = rest.trim_start_matches(|c: char| c.is_whitespace() && c != sep);
    rest.is_empty() || rest.starts_with(sep)
}

/// A cell in quotes, where two of them stand for one. `19" shelf` is none.
fn in_quotes(text: &str, sep: char) -> Option<(String, usize)> {
    let inner = text.strip_prefix('"')?;
    let mut at = 0;
    loop {
        at += inner[at..].find('"')?;
        if !inner[at + 1..].starts_with('"') {
            break;
        }
        at += 2;
    }
    ends(&inner[at + 1..], sep).then(|| (inner[..at].trim().replace("\"\"", "\""), at + 2))
}

/// A name of the library that has the comma in itself.
fn named(text: &str, sep: char) -> Option<(String, usize)> {
    NAMES.iter().filter(|(name, _)| name.contains(sep)).find_map(|(name, _)| {
        let mut at = text.char_indices();
        for letter in name.chars() {
            let (_, own) = at.next()?;
            if own != letter && plain(own.encode_utf8(&mut [0; 4])) != letter.to_string() {
                return None;
            }
        }
        let end = at.next().map_or(text.len(), |(i, _)| i);
        ends(&text[end..], sep).then(|| (text[..end].to_owned(), end))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Quantity,
    Item,
    Make,
    Model,
    /// Known, and nothing for a rack.
    Other,
}

impl Heading {
    fn of(cell: &str) -> Option<Self> {
        let cell = cell.to_lowercase();
        let words: Vec<&str> =
            cell.split(|c: char| !c.is_alphanumeric() && c != '#').filter(|w| !w.is_empty()).collect();
        let any = |known: &[&str]| words.iter().any(|w| known.contains(w));
        let all = |known: &[&str]| !words.is_empty() && words.iter().all(|w| known.contains(w));
        if any(&["qty", "quantity", "qnty"])
            || all(&["count", "amount", "pcs", "pieces", "units", "how", "many"])
        {
            return Some(Self::Quantity);
        }
        if any(&["serial", "price", "cost", "tag", "date"]) {
            return Some(Self::Other);
        }
        if any(&["model", "sku", "mpn", "pn"])
            || matches!(words[..], ["part" | "product", "number" | "no" | "code"] | ["p", "n"])
        {
            return Some(Self::Model);
        }
        if all(&["make", "maker", "manufacturer", "brand", "vendor"]) {
            return Some(Self::Make);
        }
        const ITEM: [&str; 16] = [
            "item",
            "items",
            "description",
            "product",
            "part",
            "parts",
            "name",
            "device",
            "equipment",
            "hardware",
            "gear",
            "article",
            "component",
            "asset",
            "type",
            "details",
        ];
        if all(&ITEM) {
            return Some(Self::Item);
        }
        const OTHER: [&str; 38] = [
            "#", "no", "number", "pos", "position", "line", "item", "id", "notes", "note", "remarks",
            "remark", "comments", "comment", "total", "unit", "location", "site", "building", "floor",
            "room", "rack", "status", "owner", "supplier", "height", "u", "ru", "size", "power", "watts",
            "weight", "warranty", "currency", "category", "order", "ip", "address",
        ];
        all(&OTHER).then_some(Self::Other)
    }
}

/// Which column holds what, by the headings above them.
pub(super) struct Columns {
    sep: char,
    is: Vec<Option<Heading>>,
}

/// What a row says by its columns.
#[derive(Default)]
pub(super) struct Told {
    pub quantity: Option<usize>,
    pub item: String,
    pub make: String,
    pub model: String,
    /// What the other columns hold.
    pub others: Vec<String>,
}

impl Columns {
    /// The columns, when a row holds headings.
    pub fn of(row: &Row) -> Option<Self> {
        let is: Vec<_> = row.cells.iter().map(|c| Heading::of(c)).collect();
        let has = |heading| is.contains(&Some(heading));
        let names = has(Heading::Item) || has(Heading::Model);
        let titled = row.cells.iter().filter(|c| !c.is_empty()).count();
        let all = is.iter().zip(&row.cells).all(|(h, cell)| h.is_some() || cell.is_empty());
        let digits = row.cells.iter().any(|c| c.contains(|c: char| c.is_ascii_digit()));
        (titled > 1 && names && (all || has(Heading::Quantity)) && !digits)
            .then_some(Self { sep: row.sep, is })
    }

    /// The columns, when a rule says that a row holds headings, whatever they are.
    pub fn above_rule(row: &Row) -> Self {
        Self { sep: row.sep, is: row.cells.iter().map(|c| Heading::of(c)).collect() }
    }

    /// Reads a row by its columns. `None` when it does not keep to them.
    pub fn read(&self, line: &str) -> Option<Told> {
        let row = cut(line, self.sep);
        if row.cells.len() < 2 {
            return None;
        }
        let longer = row.cells.len() > self.is.len();
        let mut told = Told::default();
        // The words below headings nobody knows. They name the item when no other column does.
        let mut strange = Vec::new();
        let mut uncounted = None;
        for (i, cell) in row.cells.into_iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            let to = match self.is.get(i).copied().flatten() {
                Some(Heading::Quantity) if told.quantity.is_none() => {
                    told.quantity = count(&cell);
                    uncounted = told.quantity.is_none().then_some(cell);
                    continue;
                }
                Some(Heading::Item) if count(&cell).is_none() => &mut told.item,
                Some(Heading::Make) => &mut told.make,
                Some(Heading::Model) => &mut told.model,
                None if count(&cell).is_none() => {
                    strange.push(cell);
                    continue;
                }
                _ => {
                    told.others.push(cell);
                    continue;
                }
            };
            if !to.is_empty() {
                to.push(' ');
            }
            to.push_str(&cell);
        }
        if longer && uncounted.is_some() {
            return None;
        }
        if told.item.is_empty() && told.model.is_empty() {
            told.item = std::mem::take(&mut strange).join(" ");
        }
        told.others.extend(strange.into_iter().chain(uncounted));
        (!told.item.is_empty() || !told.model.is_empty()).then_some(told)
    }
}

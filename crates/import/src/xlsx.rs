//! Excel workbooks: their sheets, one of them as a table.
//!
//! Only what is written in the cells is read. Formulas give the value that Excel left
//! beside them, and links to other files are never followed.

use std::collections::HashSet;

use crate::{
    ImportError,
    archive::Archive,
    csv::{self, Sheet, Table},
    limits,
    text::tidy,
    visio::Parts,
    xml::{Node, Visit},
};

/// Whether a ZIP file is a workbook.
pub(crate) fn is_workbook(archive: &Archive<'_>) -> bool {
    archive.has(WORKBOOK)
}

const WORKBOOK: &str = "xl/workbook.xml";

pub(crate) fn read(archive: Archive<'_>) -> Result<Table, ImportError> {
    let mut parts = Parts { archive, visit };
    let book = parts.xml(WORKBOOK)?.ok_or(ImportError::NothingToRead)?;
    let targets = parts.relations("xl/", "workbook.xml")?;
    let shared: Vec<String> = match parts.xml("xl/sharedStrings.xml")? {
        Some(list) => list.children_named("si").map(words).collect(),
        None => Vec::new(),
    };
    let dates = parts.xml("xl/styles.xml")?.map(|s| date_styles(&s)).unwrap_or_default();
    let since_1904 = book.child("workbookPr").and_then(|p| p.attr("date1904")).is_some_and(is_true);

    // Together no more is read than of one, so many sheets cost no more than a long one.
    let (mut read, mut left) = (Vec::new(), csv::MOST_READ);
    let sheets: Vec<&Node> = book.descendants_named("sheet").filter(|s| s.attr("state").is_none()).collect();
    for sheet in &sheets {
        let Some(target) = sheet.attr("r:id").and_then(|id| targets.get(id)) else { continue };
        let page = match parts.xml(target) {
            Ok(Some(page)) => page,
            // What is there already is worth more than one sheet that is too large.
            Err(_) if !read.is_empty() => continue,
            page => match page? {
                Some(page) => page,
                None => continue,
            },
        };
        let (mut numbers, mut rows) = (Vec::new(), Vec::new());
        let mut number = 0;
        for row in page.descendants_named("row") {
            // Blank rows are not always written, so each may say where it is.
            number = row.attr("r").and_then(|r| r.parse().ok()).unwrap_or(usize::saturating_add(number, 1));
            let mut cells: Vec<String> = Vec::new();
            for cell in row.children_named("c") {
                // Blank cells are not written, so each says where it is.
                let at = cell.attr("r").and_then(column).unwrap_or(cells.len());
                if at >= limits::MAX_COLUMNS {
                    break;
                }
                if at >= cells.len() {
                    cells.resize(at + 1, String::new());
                }
                cells[at] = value(cell, &shared, &dates, since_1904);
            }
            if cells.iter().any(|c| !c.trim().is_empty()) {
                rows.push(cells);
                numbers.push(number);
                if rows.len() >= left {
                    break;
                }
            }
        }
        if rows.is_empty() {
            continue;
        }
        let filled = fill_merged(&page, &numbers, &mut rows);
        left -= rows.len();
        let name = tidy(sheet.attr("name").unwrap_or_default(), limits::MAX_NAME);
        read.push(Sheet { name, cells: (numbers, rows), filled });
        if left == 0 {
            break;
        }
    }
    Table::from_sheets(read)
}

/// Only the first of some cells that are merged holds what all of them say, so the ones below it
/// get it as well. One across is a title or a wide text, and stays where it is.
fn fill_merged(page: &Node, numbers: &[usize], rows: &mut [Vec<String>]) -> HashSet<(usize, usize)> {
    let mut filled = HashSet::new();
    // No cell needs to be looked at twice, and a file can name the same ones without end.
    let mut left = numbers.len().saturating_mul(limits::MAX_COLUMNS);
    let ranges = page.descendants_named("mergeCell").filter_map(|m| m.attr("ref")?.split_once(':'));
    for (from, to) in ranges {
        let row =
            |cell: &str| cell.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse::<usize>().ok();
        let (Some(column), Some(first), Some(last)) = (column(from), row(from), row(to)) else { continue };
        let Ok(top) = numbers.binary_search(&first) else { continue };
        let text = rows[top].get(column).filter(|t| !t.trim().is_empty() && t.len() < limits::MAX_NAME * 4);
        let Some(text) = text.cloned() else { continue };
        if column >= limits::MAX_COLUMNS {
            continue;
        }
        for (at, number) in numbers.iter().enumerate().skip(top + 1).take_while(|(_, n)| **n <= last) {
            // They cannot overlap in a sheet that a program wrote.
            left = left.saturating_sub(1);
            if left == 0 || filled.len() >= csv::MOST_READ {
                return filled;
            }
            if rows[at].len() <= column {
                rows[at].resize(column + 1, String::new());
            }
            if rows[at][column].trim().is_empty() {
                rows[at][column].clone_from(&text);
                filled.insert((*number, column));
            }
        }
    }
    filled
}

/// Looks, widths and pictures are most of a workbook, and none of them is needed.
fn visit(node: &Node) -> Visit {
    match &*node.name {
        "f"
        | "rPh"
        | "rPr"
        | "pPr"
        | "cols"
        | "sheetViews"
        | "extLst"
        | "hyperlinks"
        | "conditionalFormatting"
        | "dataValidations"
        | "fonts"
        | "fills"
        | "borders"
        | "dxfs"
        | "cellStyleXfs"
        | "cellStyles"
        | "definedNames" => Visit::Skip,
        // Parts of a text that look different are one text.
        "r" => Visit::Inline,
        _ => Visit::Keep,
    }
}

fn words(node: &Node) -> String {
    node.children_named("t").map(|t| t.text.as_str()).collect()
}

fn value(cell: &Node, shared: &[String], dates: &[bool], since_1904: bool) -> String {
    let raw = cell.child("v").map_or("", |v| v.text.trim());
    match cell.attr("t").unwrap_or("n") {
        "s" => raw.parse::<usize>().ok().and_then(|i| shared.get(i)).cloned().unwrap_or_default(),
        "inlineStr" => cell.child("is").map(words).unwrap_or_default(),
        "b" => if raw == "1" { "yes" } else { "no" }.to_owned(),
        // "#N/A" and its like say nothing.
        "e" => String::new(),
        "n" => {
            let style = cell.attr("s").and_then(|s| s.parse::<usize>().ok());
            let is_date = style.and_then(|s| dates.get(s)).is_some_and(|d| *d);
            let day = is_date.then(|| raw.parse::<f64>().ok()).flatten();
            day.and_then(|day| date(day, since_1904)).unwrap_or_else(|| number(raw))
        }
        _ => raw.to_owned(),
    }
}

/// "1.4999999999999999" is how a sheet writes 1.5.
fn number(raw: &str) -> String {
    match raw.parse::<f64>() {
        Ok(n) if raw.len() > 15 && n.abs() < 1e15 => {
            let text = format!("{n:.10}");
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
        _ => raw.to_owned(),
    }
}

/// "C12" is in the third column, which is 2.
fn column(cell: &str) -> Option<usize> {
    let letters = cell.bytes().take_while(u8::is_ascii_alphabetic).take(4);
    letters.fold(0, |n, b| n * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1).checked_sub(1)
}

/// Which styles of cells show a number as a date.
fn date_styles(styles: &Node) -> Vec<bool> {
    let own: Vec<(&str, bool)> = styles
        .descendants_named("numFmt")
        .filter_map(|f| {
            let code = f.attr("formatCode")?.to_lowercase();
            // Words in quotes and colours in brackets are not part of it.
            let mut plain = String::new();
            let (mut quoted, mut inside) = (false, false);
            for c in code.chars() {
                match c {
                    '"' => quoted = !quoted,
                    '[' => inside = true,
                    ']' => inside = false,
                    c if !quoted && !inside => plain.push(c),
                    _ => {}
                }
            }
            Some((f.attr("numFmtId")?, plain.contains('y') || plain.contains('d')))
        })
        .collect();
    let is_date = |id: &str| match own.iter().find(|(own, _)| *own == id) {
        Some((_, is_date)) => *is_date,
        None => matches!(id.parse(), Ok(14..=17 | 22)),
    };
    let Some(looks) = styles.child("cellXfs") else { return Vec::new() };
    looks.children_named("xf").map(|x| x.attr("numFmtId").is_some_and(is_date)).collect()
}

/// A day as a sheet counts them, written as 2026-12-27.
fn date(day: f64, since_1904: bool) -> Option<String> {
    if !(1. ..2_958_466.).contains(&day) {
        return None;
    }
    // Excel takes 1900 for a leap year, so its count is one too high after February.
    let days = day as i64 + if since_1904 { 1_462 } else { 0 } - 25_569;
    // The usual way from days to a date, by eras of 400 years that begin in March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let m = (5 * of_year + 2) / 153;
    let (day, month) = (of_year - (153 * m + 2) / 5 + 1, if m < 10 { m + 3 } else { m - 9 });
    Some(format!("{:04}-{month:02}-{day:02}", year + era * 400 + i64::from(month <= 2)))
}

fn is_true(text: &str) -> bool {
    matches!(text, "1" | "true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_and_dates_are_where_and_what_the_sheet_says() {
        assert_eq!(["A1", "C12", "Z3", "AB7", "7"].map(column), [Some(0), Some(2), Some(25), Some(27), None]);
        assert_eq!(date(43_528., false).as_deref(), Some("2019-03-04"));
        assert_eq!(date(46_383.75, false).as_deref(), Some("2026-12-27"));
        assert_eq!(date(0., false), None);
        assert_eq!(["12", "1.4999999999999999", "0.30000000000000004"].map(number), ["12", "1.5", "0.3"]);
    }
}

//! Builds small `.vsdx` files in memory, laid out the way Visio writes them.

use std::io::{Cursor, Write};

use zip::{ZipWriter, write::SimpleFileOptions};

const NS: &str = "xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

#[derive(Clone, Default)]
pub struct Shape<'a> {
    pub id: u32,
    pub master: &'a str,
    pub at: Option<(f64, f64)>,
    pub size: Option<(f64, f64)>,
    pub text: Option<&'a str>,
    pub data: &'a [(&'a str, &'a str)],
    /// Shapes inside this one, already written.
    pub inner: String,
    /// A line drawn between two points without being attached.
    pub line: Option<[f64; 4]>,
}

pub struct Page {
    pub name: &'static str,
    pub shapes: String,
    pub connects: String,
    pub background: bool,
}

#[derive(Default)]
pub struct Visio {
    masters: Vec<String>,
}

fn cell(name: &str, value: impl std::fmt::Display) -> String {
    format!("<Cell N='{name}' V='{value}'/>")
}

/// Packs files into a ZIP.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

impl Visio {
    fn master(&mut self, name: &str) -> usize {
        match self.masters.iter().position(|m| m == name) {
            Some(place) => place + 2,
            None => {
                self.masters.push(name.to_owned());
                self.masters.len() + 1
            }
        }
    }

    pub fn shape(&mut self, s: Shape<'_>) -> String {
        let kind = if s.inner.is_empty() { "Shape" } else { "Group" };
        let mut out = format!("<Shape ID='{}' Type='{kind}'", s.id);
        if !s.master.is_empty() {
            out += &format!(" Master='{}'", self.master(s.master));
        }
        out += ">";
        if let Some((x, y)) = s.at {
            out += &(cell("PinX", x) + &cell("PinY", y));
        }
        if let Some((w, h)) = s.size {
            out += &(cell("Width", w) + &cell("Height", h));
        }
        if let Some(points) = s.line {
            for (name, value) in ["BeginX", "BeginY", "EndX", "EndY"].iter().zip(points) {
                out += &cell(name, value);
            }
        }
        out += "<Section N='Geometry' IX='0'><Row T='MoveTo' IX='1'><Cell N='X' V='0'/></Row></Section>";
        if !s.data.is_empty() {
            out += "<Section N='Property'>";
            for (label, value) in s.data {
                let name = label.replace(' ', "");
                out += &format!("<Row N='{name}'>{}{}</Row>", cell("Value", value), cell("Label", label));
            }
            out += "</Section>";
        }
        if let Some(text) = s.text {
            out += &format!("<Text><cp IX='0'/>{text}\n</Text>");
        }
        if !s.inner.is_empty() {
            out += &format!("<Shapes>{}</Shapes>", s.inner);
        }
        out + "</Shape>"
    }

    /// A device-like shape: a stencil, a place and some text.
    pub fn device(&mut self, id: u32, master: &str, x: f64, y: f64, text: &str) -> String {
        self.shape(Shape { id, master, at: Some((x, y)), text: Some(text), ..Shape::default() })
    }

    /// A connector attached at both ends: the shape, and the rows that attach it.
    pub fn wire(&mut self, id: u32, from: u32, to: u32, text: Option<&str>) -> (String, String) {
        let row = |end: &str, sheet: u32| {
            format!("<Connect FromSheet='{id}' FromCell='{end}' ToSheet='{sheet}' ToCell='PinX'/>")
        };
        let line = Some([-50., -50., -60., -60.]);
        let shape = self.shape(Shape { id, master: "Dynamic connector", line, text, ..Shape::default() });
        (shape, row("BeginX", from) + &row("EndX", to))
    }

    pub fn build(&self, pages: &[Page]) -> Vec<u8> {
        let relations = |folder: &str, count: usize| {
            let rows: String = (1..=count)
                .map(|i| format!("<Relationship Id=\"rId{i}\" Type=\"x\" Target=\"{folder}{i}.xml\"/>"))
                .collect();
            format!("<Relationships>{rows}</Relationships>")
        };
        let index: String = pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let background = if p.background { " Background='1'" } else { "" };
                format!(
                    "<Page ID='{i}' NameU='Page-{i}' Name='{}'{background}><PageSheet>{}</PageSheet><Rel r:id='rId{}'/></Page>",
                    p.name,
                    cell("PageHeight", 8.5),
                    i + 1
                )
            })
            .collect();
        let masters: String = self
            .masters
            .iter()
            .enumerate()
            .map(|(i, m)| format!("<Master ID='{}' NameU='{m}'><Rel r:id='rId{}'/></Master>", i + 2, i + 1))
            .collect();
        let mut files = vec![
            ("visio/pages/pages.xml".to_owned(), format!("<?xml version='1.0'?><Pages {NS}>{index}</Pages>")),
            ("visio/pages/_rels/pages.xml.rels".to_owned(), relations("page", pages.len())),
            ("visio/masters/masters.xml".to_owned(), format!("<Masters {NS}>{masters}</Masters>")),
            ("visio/masters/_rels/masters.xml.rels".to_owned(), relations("master", self.masters.len())),
        ];
        for (i, p) in pages.iter().enumerate() {
            files.push((
                format!("visio/pages/page{}.xml", i + 1),
                format!(
                    "<PageContents {NS}><Shapes>{}</Shapes><Connects>{}</Connects></PageContents>",
                    p.shapes, p.connects
                ),
            ));
        }
        for (i, master) in self.masters.iter().enumerate() {
            let line = if master.contains("connector") { cell("BeginX", 0) } else { String::new() };
            files.push((
                format!("visio/masters/master{}.xml", i + 1),
                format!(
                    "<MasterContents {NS}><Shapes><Shape ID='5'>{}{}{line}</Shape></Shapes></MasterContents>",
                    cell("Width", 0.8),
                    cell("Height", 0.6)
                ),
            ));
        }
        let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), b.as_bytes())).collect();
        zip(&files)
    }

    /// One page called "P".
    pub fn page(&self, shapes: String, connects: String) -> Vec<u8> {
        self.build(&[Page { name: "P", shapes, connects, background: false }])
    }
}

/// Router, switch and server joined up, a frame round them, a title and a speck;
/// a second page; and a background page.
pub fn office() -> Vec<u8> {
    let mut v = Visio::default();
    let (a, a_ends) = v.wire(20, 1, 2, Some("Gi0/1"));
    let (b, b_ends) = v.wire(21, 2, 3, None);
    let (c, c_ends) = v.wire(9, 1, 2, None);
    let plain = |id, at, size, text| Shape { id, at: Some(at), size: Some(size), text, ..Shape::default() };
    let frame = v.shape(plain(30, (4., 4.), (7., 6.), Some("Server room")));
    let server = v.shape(Shape {
        id: 3,
        master: "Web server",
        at: Some((2., 2.)),
        data: &[
            ("Network Name", "www1"),
            ("IP Address", "10.0.0.80"),
            ("Manufacturer", "Dell"),
            ("Serial Number", "ABC123"),
        ],
        ..Shape::default()
    });
    let shapes = [
        frame,
        v.device(1, "Router", 4., 6., "edge-rtr1&#x2028;10.0.0.1"),
        v.device(2, "Workgroup switch", 4., 4., "core-sw1"),
        server,
        a,
        b,
        v.shape(plain(40, (9., 8.), (3., 0.4), Some("Drawn by Sam"))),
        v.shape(plain(41, (9., 1.), (0.4, 0.4), None)),
    ];
    let branch = v.device(1, "Firewall", 2., 6., "br-fw1") + &v.device(2, "PC", 2., 4., "Reception") + &c;
    let title = v.shape(plain(1, (5., 1.), (4., 0.5), Some("Confidential")));
    v.build(&[
        Page { name: "Head office", shapes: shapes.concat(), connects: a_ends + &b_ends, background: false },
        Page { name: "Branch", shapes: branch, connects: c_ends, background: false },
        Page { name: "Frame", shapes: title, connects: String::new(), background: true },
    ])
}

/// The name of a sheet, its rows from A1 on, and the cells that are merged.
type Sheet<'a> = (&'a str, &'a [&'a [&'a str]], &'a [&'a str]);

#[allow(dead_code)]
pub fn workbook(sheets: &[Sheet]) -> Vec<u8> {
    let (mut book, mut links) = (String::new(), String::new());
    let mut parts: Vec<(String, String)> = Vec::new();
    for (i, (name, rows, merged)) in sheets.iter().enumerate() {
        book += &format!(r#"<sheet name="{name}" r:id="r{i}"/>"#);
        links += &format!(r#"<Relationship Id="r{i}" Target="worksheets/{i}.xml"/>"#);
        let mut own = String::from("<worksheet><sheetData>");
        for (n, row) in rows.iter().enumerate() {
            own += &format!(r#"<row r="{}">"#, n + 1);
            for (c, cell) in row.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
                let at = char::from(b'A' + c as u8);
                own += &format!(r#"<c r="{at}{}" t="inlineStr"><is><t>{cell}</t></is></c>"#, n + 1);
            }
            own += "</row>";
        }
        let merged: String = merged.iter().map(|m| format!(r#"<mergeCell ref="{m}"/>"#)).collect();
        own += &format!("</sheetData><mergeCells>{merged}</mergeCells></worksheet>");
        parts.push((format!("xl/worksheets/{i}.xml"), own));
    }
    parts.push((
        "xl/workbook.xml".into(),
        format!(r#"<workbook xmlns:r="x"><sheets>{book}</sheets></workbook>"#),
    ));
    parts.push(("xl/_rels/workbook.xml.rels".into(), format!("<Relationships>{links}</Relationships>")));
    zip(&parts.iter().map(|(name, text)| (name.as_str(), text.as_bytes())).collect::<Vec<_>>())
}

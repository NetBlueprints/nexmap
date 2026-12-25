//! Writes contact sheets of all the art as SVG, to judge it by eye.
//!
//! `cargo run -p nexmap-art --example sheet -- <dir>`

use nexmap_art::*;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs, io};

struct Sheet {
    width: f32,
    body: String,
    theme: Theme,
}

impl Sheet {
    fn new(width: f32, theme: Theme) -> Self {
        Sheet { width, body: String::new(), theme }
    }

    fn label(&mut self, x: f32, y: f32, text: &str) {
        let _ = write!(
            self.body,
            r##"<text x="{x}" y="{y}" font-family="Geist Mono, monospace" font-size="9" fill="#808080" text-anchor="middle">{text}</text>"##
        );
    }

    fn icon(&mut self, icon: Icon, x: f32, y: f32, px: f32) {
        let _ = write!(
            self.body,
            r#"<svg x="{x}" y="{y}" width="{px}" height="{px}" viewBox="0 0 24 24" color="{}">{}</svg>"#,
            hex(self.theme.ink()),
            svg_parts(icon)
        );
    }

    fn model(&mut self, look: Look, detail: Detail, x: f32, y: f32, px: f32) {
        let inner = model_svg_parts(model(look, detail), self.theme, VIEW / px);
        let _ = write!(
            self.body,
            r#"<svg x="{x}" y="{y}" width="{px}" height="{px}" viewBox="0 0 {VIEW} {VIEW}">{inner}</svg>"#
        );
    }

    /// Places a finished SVG document.
    fn nest(&mut self, svg: &str, x: f32, y: f32, w: f32, h: f32) {
        let _ = write!(self.body, r#"<svg x="{x}" y="{y}" width="{w}" height="{h}">{svg}</svg>"#);
    }

    fn write(self, dir: &std::path::Path, name: &str, height: f32) -> io::Result<()> {
        let (w, page) = (self.width, hex(self.theme.page()));
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{height}" viewBox="0 0 {w} {height}"><rect width="100%" height="100%" fill="{page}"/>{}</svg>"#,
            self.body
        );
        let path = dir.join(name);
        fs::write(&path, svg)?;
        println!("{}", path.display());
        Ok(())
    }
}

fn main() -> io::Result<()> {
    let Some(dir) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Give a folder to write the sheets to.");
        std::process::exit(2);
    };
    fs::create_dir_all(&dir)?;
    for (theme, name) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        icons(&dir, theme, name)?;
        for (detail, level, px, columns) in [
            (Detail::Low, "low", 96., 12),
            (Detail::Medium, "medium", 180., 7),
            (Detail::High, "high", 380., 4),
        ] {
            let cell = [px + 24., px + 30.];
            // Pages of a size that can still be looked at whole.
            let looks: Vec<Look> = Look::all().collect();
            for (page, looks) in looks.chunks(columns * 9).enumerate() {
                let mut sheet = Sheet::new(cell[0] * columns as f32, theme);
                for (i, &look) in looks.iter().enumerate() {
                    let (x, y) = ((i % columns) as f32 * cell[0], (i / columns) as f32 * cell[1]);
                    sheet.model(look, detail, x + 12., y + 6., px);
                    let count = model(look, detail).polys.len();
                    let name = format!("{} {} {count}", look.device().slug(), look.slug());
                    sheet.label(x + cell[0] / 2., y + px + 20., &name);
                }
                let rows = looks.len().div_ceil(columns);
                sheet.write(
                    &dir,
                    &format!("models-{level}-{name}-{}.svg", page + 1),
                    cell[1] * rows as f32,
                )?;
            }
        }
        // Sizes a canvas really uses, without labels.
        let mut sheet = Sheet::new(16. * 76., theme);
        for (i, look) in Look::all().enumerate() {
            let (x, y) = ((i % 16) as f32 * 76. + 14., (i / 16) as f32 * 76. + 14.);
            sheet.model(look, Detail::for_size(48.), x, y, 48.);
        }
        let rows = Look::all().count().div_ceil(16);
        sheet.write(&dir, &format!("models-48px-{name}.svg"), 76. * rows as f32)?;

        let mut sheet = Sheet::new(3. * 260., theme);
        for (i, scene) in Scene::ALL.into_iter().enumerate() {
            let (x, y) = ((i % 3) as f32 * 260. + 10., (i / 3) as f32 * 190. + 8.);
            sheet.nest(&scene_svg(scene, theme), x, y, SCENE_SIZE[0], SCENE_SIZE[1]);
            sheet.label(x + 120., y + 174., scene.slug());
        }
        sheet.write(&dir, &format!("scenes-{name}.svg"), 3. * 190. + 8.)?;

        let mut sheet = Sheet::new(720., theme);
        let mut x = 20.;
        for px in [16., 24., 32., 48., 96., 192.] {
            sheet.nest(&app_icon_svg(theme), x, 20., px, px);
            sheet.nest(&mark_svg(theme), x, 230., px, px);
            x += px + 28.;
        }
        sheet.write(&dir, &format!("mark-{name}.svg"), 440.)?;
        fs::write(dir.join(format!("app-icon-{name}.svg")), app_icon_svg(theme))?;
    }
    for detail in Detail::ALL {
        let counts: Vec<usize> = Look::all().map(|look| model(look, detail).polys.len()).collect();
        let total: usize = counts.iter().sum();
        println!(
            "{detail:?}: {} to {} polygons, {} on average",
            counts.iter().min().unwrap_or(&0),
            counts.iter().max().unwrap_or(&0),
            total / counts.len().max(1)
        );
    }
    println!(
        "{} icons, {} devices, {} looks, {} scenes",
        Icon::ALL.len(),
        Device::ALL.len(),
        Look::all().count(),
        Scene::ALL.len()
    );
    Ok(())
}

fn icons(dir: &std::path::Path, theme: Theme, name: &str) -> io::Result<()> {
    let columns = 10;
    let cell = [124., 86.];
    let mut sheet = Sheet::new(cell[0] * columns as f32, theme);
    for (i, &icon) in Icon::ALL.iter().enumerate() {
        let (x, y) = ((i % columns) as f32 * cell[0], (i / columns) as f32 * cell[1]);
        sheet.icon(icon, x + 10., y + 40., 16.);
        sheet.icon(icon, x + 32., y + 34., 24.);
        sheet.icon(icon, x + 64., y + 14., 48.);
        sheet.label(x + cell[0] / 2., y + 76., icon.slug());
    }
    let rows = Icon::ALL.len().div_ceil(columns);
    sheet.write(dir, &format!("icons-{name}.svg"), cell[1] * rows as f32)
}

//! Writes drawings as a PDF: vector shapes, real text that can be searched and
//! copied, and each device model stored once however often it is used.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use nexmap_art::Rgb;
use nexmap_model::Rect;
use nexmap_picture::Room;
use pdf_writer::{
    Content, Filter, Finish, Name, Pdf, Ref, Str, TextStr,
    types::{
        CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, TextRenderingMode, UnicodeCmap,
    },
};
use resvg::{
    tiny_skia::{PathSegment, Pixmap, Transform},
    usvg,
};

use crate::{
    draw::{Affine, Anchor, Drawing, Item, Paint, Seg, Text},
    fonts::{self, Font, zlib},
    progress, raster, svg, typefaces,
};

/// What the file says about itself, and how it prints.
#[derive(Clone, Debug, Default)]
pub(crate) struct Meta<'a> {
    pub title: &'a str,
    /// Print at its true size: labels must line up with their sheet.
    pub true_size: bool,
}

/// Radius of a circle to the length of its Bézier handles.
const ROUND: f64 = 0.552_284_8;

#[derive(Default)]
struct Writer {
    /// The glyphs used of each face, and the letter each stands for.
    glyphs: BTreeMap<Font, BTreeMap<u16, char>>,
    /// Opacity in thousandths, as (fill, stroke).
    fades: BTreeSet<(u16, u16)>,
    images: HashMap<String, (usize, Option<raster::Pixels>)>,
    room: Room,
}

/// Page after page of drawings.
pub(crate) fn write(pages: &[Drawing], meta: &Meta) -> Vec<u8> {
    let mut writer = Writer::default();
    let mut symbols: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    let mut parts = progress::stage(pages.len());
    let contents: Vec<Vec<u8>> = pages
        .iter()
        .map(|page| {
            parts.next();
            for (name, items) in &page.symbols {
                if !symbols.contains_key(name) {
                    let mut c = Content::new();
                    items.iter().for_each(|i| writer.item(&mut c, i));
                    symbols.insert(name, zlib(&c.finish()));
                }
            }
            let mut c = Content::new();
            // PDF counts up from the bottom left.
            let (k, view) = (page.unit.points(), page.view);
            c.transform([k, 0., 0., -k, -view.x * k, (view.y + view.height) * k].map(|n| n as f32));
            if let Some(ground) = page.ground {
                let Rect { x, y, width, height } = view;
                writer.item(&mut c, &Item::rect(x, y, width, height, 0., Paint::fill(ground)));
            }
            page.items.iter().for_each(|i| writer.item(&mut c, i));
            zlib(&c.finish())
        })
        .collect();

    let mut last = 0;
    let mut next = || {
        last += 1;
        Ref::new(last)
    };
    let mut pdf = Pdf::new();
    let (catalog, tree, resources, info) = (next(), next(), next(), next());
    let page_refs: Vec<(Ref, Ref)> = pages.iter().map(|_| (next(), next())).collect();
    {
        let mut c = pdf.catalog(catalog);
        c.pages(tree);
        let mut preferences = c.viewer_preferences();
        preferences.display_doc_title(true);
        if meta.true_size {
            preferences.pair(Name(b"PrintScaling"), Name(b"None"));
        }
    }
    let title = crate::names::line(meta.title, 200);
    pdf.document_info(info).title(TextStr(&title)).producer(TextStr("NexMap"));
    pdf.pages(tree).kids(page_refs.iter().map(|p| p.0)).count(page_refs.len() as i32);
    for ((page, content), ((id, content_id), drawing)) in
        pages.iter().zip(&contents).zip(page_refs.iter().zip(pages))
    {
        let k = page.unit.points();
        let size = pdf_writer::Rect::new(
            0.,
            0.,
            (drawing.view.width.max(1.) * k) as f32,
            (drawing.view.height.max(1.) * k) as f32,
        );
        let mut p = pdf.page(*id);
        p.media_box(size).parent(tree).contents(*content_id);
        p.pair(Name(b"Resources"), resources);
        p.finish();
        pdf.stream(*content_id, content).filter(Filter::FlateDecode);
    }

    let fonts: Vec<(Font, Ref)> = writer.glyphs.keys().map(|f| (*f, next())).collect();
    for (font, id) in &fonts {
        if let Some(glyphs) = writer.glyphs.get(font) {
            embed(&mut pdf, *font, glyphs, *id, &mut next);
        }
    }
    let symbol_refs: Vec<(&str, Ref)> = symbols.keys().map(|n| (*n, next())).collect();
    for (name, id) in &symbol_refs {
        let side = nexmap_art::VIEW;
        let mut form = pdf.form_xobject(*id, &symbols[name]);
        form.filter(Filter::FlateDecode);
        // Lines are half outside the shapes they outline.
        form.bbox(pdf_writer::Rect::new(-side, -side, 2. * side, 2. * side));
        form.pair(Name(b"Resources"), resources);
    }
    let mut images: Vec<_> = writer.images.into_values().filter_map(|(n, p)| Some((n, p?))).collect();
    images.sort_by_key(|i| i.0);
    let image_refs: Vec<(usize, Ref)> = images.iter().map(|(n, _)| (*n, next())).collect();
    for ((_, pixels), (_, id)) in images.iter().zip(&image_refs) {
        let mask = pixels.alpha.as_ref().map(|alpha| (alpha, next()));
        let data = zlib(&pixels.rgb);
        let mut image = pdf.image_xobject(*id, &data);
        image.filter(Filter::FlateDecode);
        image.width(pixels.width as i32).height(pixels.height as i32);
        image.color_space().device_rgb();
        image.bits_per_component(8);
        if let Some((_, mask)) = mask {
            image.s_mask(mask);
        }
        image.finish();
        if let Some((alpha, id)) = mask {
            let data = zlib(alpha);
            let mut image = pdf.image_xobject(id, &data);
            image.filter(Filter::FlateDecode);
            image.width(pixels.width as i32).height(pixels.height as i32);
            image.color_space().device_gray();
            image.bits_per_component(8);
        }
    }

    let mut r = pdf.indirect(resources).start::<pdf_writer::writers::Resources>();
    let mut dict = r.fonts();
    for (font, id) in fonts {
        dict.pair(Name(font_name(font).as_bytes()), id);
    }
    dict.finish();
    let mut dict = r.x_objects();
    for (name, id) in symbol_refs {
        dict.pair(Name(name.as_bytes()), id);
    }
    for (n, id) in image_refs {
        dict.pair(Name(image_name(n).as_bytes()), id);
    }
    dict.finish();
    let mut dict = r.ext_g_states();
    for fade in &writer.fades {
        let part = |n: u16| f32::from(n) / 1000.;
        let mut state =
            dict.insert(Name(fade_name(*fade).as_bytes())).start::<pdf_writer::writers::ExtGraphicsState>();
        state.non_stroking_alpha(part(fade.0)).stroking_alpha(part(fade.1));
    }
    dict.finish();
    r.finish();
    pdf.finish()
}

fn font_name(font: Font) -> String {
    format!("F{}", font as u8)
}

fn image_name(n: usize) -> String {
    format!("Im{n}")
}

fn fade_name((fill, stroke): (u16, u16)) -> String {
    format!("G{fill}-{stroke}")
}

fn embed(pdf: &mut Pdf, font: Font, glyphs: &BTreeMap<u16, char>, id: Ref, next: &mut dyn FnMut() -> Ref) {
    let (cid, descriptor, file, cmap) = (next(), next(), next(), next());
    // The six letters mark it as a part of the font.
    let name = format!("NEXMAP+{}", font.postscript());
    let name = Name(name.as_bytes());
    let system = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 };
    pdf.type0_font(id)
        .base_font(name)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);
    let face = font.face();
    let em = f32::from(face.units_per_em());
    let part = |n: i16| f32::from(n) / em * 1000.;
    let mut c = pdf.cid_font(cid);
    c.subtype(CidFontType::Type2).base_font(name).system_info(system).font_descriptor(descriptor);
    c.default_width(0.).cid_to_gid_map_predefined(Name(b"Identity"));
    let mut widths = c.widths();
    for glyph in glyphs.keys() {
        let width = face.glyph_hor_advance(ttf_parser::GlyphId(*glyph)).unwrap_or(0);
        widths.consecutive(*glyph, [f32::from(width) / em * 1000.]);
    }
    widths.finish();
    c.finish();
    let bounds = face.global_bounding_box();
    let mut flags = FontFlags::NON_SYMBOLIC;
    flags.set(FontFlags::FIXED_PITCH, font.family() == "Geist Mono");
    pdf.font_descriptor(descriptor)
        .name(name)
        .flags(flags)
        .bbox(pdf_writer::Rect::new(
            part(bounds.x_min),
            part(bounds.y_min),
            part(bounds.x_max),
            part(bounds.y_max),
        ))
        .italic_angle(0.)
        .ascent(part(face.ascender()))
        .descent(part(face.descender()))
        .cap_height(part(face.capital_height().unwrap_or(700)))
        .stem_v(80.)
        .font_file2(file);
    let data = fonts::truetype(font, &glyphs.keys().copied().collect());
    let packed = zlib(&data);
    pdf.stream(file, &packed).filter(Filter::FlateDecode).pair(Name(b"Length1"), data.len() as i32);
    let mut map = UnicodeCmap::new(Name(b"NexMap"), system);
    glyphs.iter().for_each(|(glyph, c)| map.pair(*glyph, *c));
    pdf.cmap(cmap, &map.finish());
}

fn rgb(colour: Rgb) -> [f32; 3] {
    colour.map(|c| f32::from(c) / 255.)
}

impl Writer {
    fn fade(&mut self, c: &mut Content, fill: f64, stroke: f64) {
        let part = |n: f64| (n.clamp(0., 1.) * 1000.).round() as u16;
        let fade = (part(fill), part(stroke));
        self.fades.insert(fade);
        c.set_parameters(Name(fade_name(fade).as_bytes()));
    }

    /// Paints the path just drawn. Its opacity, if any, lasts until the state is
    /// restored.
    fn paint(&mut self, c: &mut Content, paint: &Paint, path: impl FnOnce(&mut Content)) {
        let fades = [paint.fill.map_or(1., |f| f.1), paint.stroke.as_ref().map_or(1., |s| s.opacity)];
        let own_state = fades != [1., 1.] || paint.stroke.as_ref().is_some_and(|s| !s.dash.is_empty());
        if own_state {
            c.save_state();
            self.fade(c, fades[0], fades[1]);
        }
        if let Some((colour, _)) = paint.fill {
            let [r, g, b] = rgb(colour);
            c.set_fill_rgb(r, g, b);
        }
        if let Some(stroke) = &paint.stroke {
            let [r, g, b] = rgb(stroke.colour);
            c.set_stroke_rgb(r, g, b).set_line_width(stroke.width as f32);
            let (cap, join) = if stroke.round {
                (LineCapStyle::RoundCap, LineJoinStyle::RoundJoin)
            } else {
                (LineCapStyle::ButtCap, LineJoinStyle::MiterJoin)
            };
            c.set_line_cap(cap).set_line_join(join);
            if !stroke.dash.is_empty() {
                c.set_dash_pattern(stroke.dash.iter().map(|n| *n as f32), 0.);
            }
        }
        path(c);
        match (paint.fill.is_some(), paint.stroke.is_some()) {
            (true, true) => c.fill_nonzero_and_stroke(),
            (true, false) => c.fill_nonzero(),
            (false, true) => c.stroke(),
            (false, false) => c.end_path(),
        };
        if own_state {
            c.restore_state();
        }
    }

    fn item(&mut self, c: &mut Content, item: &Item) {
        progress::check();
        match item {
            Item::Path { segs, paint } => self.paint(c, paint, |c| path(c, segs)),
            Item::Rect { rect: r, radius, paint } => self.paint(c, paint, |c| {
                if *radius > 0. {
                    rounded(c, *r, *radius);
                } else {
                    c.rect(r.x as f32, r.y as f32, r.width as f32, r.height as f32);
                }
            }),
            Item::Ellipse { centre: p, radii: r, paint } => {
                let rect = Rect { x: p.x - r.x, y: p.y - r.y, width: 2. * r.x, height: 2. * r.y };
                self.paint(c, paint, |c| rounded(c, rect, f64::INFINITY));
            }
            Item::Text(text) => self.text(c, text),
            Item::Image { at, href, opacity } => {
                let Affine([a, b, d, e, x, y]) = *at;
                let count = self.images.len();
                let (n, pixels) = self
                    .images
                    .entry(href.to_string())
                    .or_insert_with(|| (count, raster::decode(href, a.hypot(b), d.hypot(e), &mut self.room)));
                if pixels.is_none() {
                    return;
                }
                let name = image_name(*n);
                c.save_state();
                self.fade(c, *opacity, 1.);
                // A PDF picture stands on its foot, and the page is upside down here.
                c.transform([a, b, -d, -e, x + d, y + e].map(|n| n as f32));
                c.x_object(Name(name.as_bytes()));
                c.restore_state();
            }
            Item::Use { symbol, x, y, scale } => {
                c.save_state();
                c.transform([*scale, 0., 0., *scale, *x, *y].map(|n| n as f32));
                c.x_object(Name(symbol.as_bytes()));
                c.restore_state();
            }
            Item::Group(group) => {
                let own = group.transform != Affine::NONE || group.clip.is_some();
                if own {
                    c.save_state();
                    c.transform(group.transform.0.map(|n| n as f32));
                }
                if let Some(r) = group.clip {
                    c.rect(r.x as f32, r.y as f32, r.width as f32, r.height as f32).clip_nonzero().end_path();
                }
                group.items.iter().for_each(|i| self.item(c, i));
                if own {
                    c.restore_state();
                }
            }
        }
    }

    fn text(&mut self, c: &mut Content, t: &Text) {
        if t.text.is_empty() {
            return;
        }
        let glyphs: Option<Vec<(u16, char)>> =
            t.text.chars().map(|c| t.font.glyph(c).map(|g| (g.0, c))).collect();
        let Some(glyphs) = glyphs else { return self.outlined(c, t) };
        let used = self.glyphs.entry(t.font).or_default();
        let mut codes = Vec::with_capacity(glyphs.len() * 2);
        for (glyph, letter) in glyphs {
            used.entry(glyph).or_insert(letter);
            codes.extend(glyph.to_be_bytes());
        }
        let x = match t.anchor {
            Anchor::Start => t.at.x,
            Anchor::Middle => t.at.x - t.width() / 2.,
            Anchor::End => t.at.x - t.width(),
        };
        let lean = if t.italic { 0.2 } else { 0. };
        let show = |c: &mut Content, mode: TextRenderingMode| {
            c.begin_text();
            c.set_font(Name(font_name(t.font).as_bytes()), t.size as f32);
            c.set_char_spacing(t.tracking as f32);
            c.set_text_rendering_mode(mode);
            // Upright again: the page is upside down.
            c.set_text_matrix([1., 0., lean, -1., x as f32, t.at.y as f32]);
            c.show(Str(&codes));
            c.end_text();
        };
        if let Some((colour, width)) = t.halo {
            let [r, g, b] = rgb(colour);
            c.set_stroke_rgb(r, g, b).set_line_width(width as f32).set_line_join(LineJoinStyle::RoundJoin);
            show(c, TextRenderingMode::Stroke);
        }
        let [r, g, b] = rgb(t.colour);
        c.set_fill_rgb(r, g, b);
        show(c, TextRenderingMode::Fill);
    }

    /// Text with letters the document's fonts lack, drawn as shapes from the
    /// system's fonts. The words are noted beside it, which some readers use for
    /// searching and copying.
    fn outlined(&mut self, c: &mut Content, t: &Text) {
        let (coloured, plain): (Vec<_>, Vec<_>) = typefaces::split(t)
            .into_iter()
            .partition(|part| part.family.as_deref().is_some_and(typefaces::in_shapes));
        c.begin_marked_content_with_properties(Name(b"Span")).properties().actual_text(TextStr(&t.text));
        self.outlines(c, t, plain);
        coloured.iter().for_each(|part| self.coloured(c, part));
        c.end_marked_content();
    }

    fn outlines(&mut self, c: &mut Content, t: &Text, parts: Vec<Text>) {
        let size = crate::draw::Drawing {
            view: Rect { x: t.at.x - 1., y: t.at.y - 1., width: 2., height: 2. },
            items: parts.into_iter().map(Item::Text).collect(),
            ..Drawing::default()
        };
        let source = svg::write(&size, svg::Fonts::Named);
        let Ok(tree) = usvg::Tree::from_str(&source, &raster::options(false)) else { return };
        c.save_state();
        // The reader moves the view's corner to 0,0.
        c.transform([1., 0., 0., 1., (t.at.x - 1.) as f32, (t.at.y - 1.) as f32]);
        self.shapes(c, tree.root(), Transform::identity());
        c.restore_state();
    }

    /// Letters made of coloured shapes, as a picture that is sharp on paper too.
    fn coloured(&mut self, c: &mut Content, t: &Text) {
        const PIXELS: f64 = 144.;
        // Some reach over their line.
        let (above, below, beside) = (1.2 * t.size, 0.5 * t.size, 0.2 * t.size);
        let area = Rect {
            x: t.at.x - beside,
            y: t.at.y - above,
            width: typefaces::width(t) + 2. * beside,
            height: above + below,
        };
        let n = self.images.len();
        let family = t.family.as_deref().unwrap_or_default();
        let key = format!("coloured {family} {} {:?} {:?} {}", t.size, t.colour, t.halo, t.text);
        let (n, pixels) = self.images.entry(key).or_insert_with(|| {
            let alone = Drawing { view: area, items: vec![Item::Text(t.clone())], ..Drawing::default() };
            let made = raster::render(&alone, PIXELS / t.size.max(1e-3)).ok();
            (n, made.map(|(pixels, _)| raster::Pixels::of(&pixels)))
        });
        if pixels.is_none() {
            return;
        }
        let name = image_name(*n);
        let [x, y, w, h] = [area.x, area.y, area.width, area.height].map(|n| n as f32);
        c.save_state();
        c.transform([w, 0., 0., -h, x, y + h]);
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
    }

    fn shapes(&mut self, c: &mut Content, group: &usvg::Group, place: Transform) {
        let place = place.pre_concat(group.transform());
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.shapes(c, group, place),
                usvg::Node::Text(text) => self.shapes(c, text.flattened(), place),
                usvg::Node::Path(shape) => {
                    let colour = |paint: &usvg::Paint| match paint {
                        usvg::Paint::Color(c) => [c.red, c.green, c.blue],
                        _ => crate::colour::INK,
                    };
                    let fill = shape.fill().map(|f| (colour(f.paint()), f64::from(f.opacity().get())));
                    let stroke = shape.stroke().map(|s| (colour(s.paint()), f64::from(s.width().get())));
                    let Some(data) = shape.data().clone().transform(shape.abs_transform()) else { continue };
                    // The outline is a halo, so it goes behind the letter.
                    let under = stroke.map(|(colour, width)| Paint::line(colour, width));
                    let over = fill.map(|fill| Paint { fill: Some(fill), stroke: None });
                    for paint in under.iter().chain(&over) {
                        self.paint(c, paint, |c| skia_path(c, &data));
                    }
                }
                usvg::Node::Image(image) => self.letter(c, image, place),
            }
        }
    }

    /// A letter that is a picture, as emoji in colour are. `place` is where the picture's own
    /// measures are on the page.
    fn letter(&mut self, c: &mut Content, image: &usvg::Image, place: Transform) {
        let usvg::ImageKind::PNG(data) = image.kind() else { return };
        let area = image.bounding_box();
        let n = self.images.len();
        // The same letter is the same picture, however often it is there.
        let entry = self.images.entry(format!("letter {:x}", fingerprint(data)));
        let (n, pixels) =
            entry.or_insert_with(|| (n, Pixmap::decode_png(data).ok().map(|p| raster::Pixels::of(&p))));
        if pixels.is_none() {
            return;
        }
        let name = image_name(*n);
        c.save_state();
        c.transform([place.sx, place.ky, place.kx, place.sy, place.tx, place.ty]);
        c.transform([area.width(), 0., 0., -area.height(), area.x(), area.y() + area.height()]);
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
    }
}

fn fingerprint(data: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash as _, Hasher};
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    Hasher::finish(&hasher)
}

fn skia_path(c: &mut Content, path: &resvg::tiny_skia::Path) {
    let mut pen = [0f32; 2];
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                c.move_to(p.x, p.y);
                pen = [p.x, p.y];
            }
            PathSegment::LineTo(p) => {
                c.line_to(p.x, p.y);
                pen = [p.x, p.y];
            }
            PathSegment::QuadTo(q, p) => {
                let near = |a: f32, b: f32| a + (b - a) * 2. / 3.;
                c.cubic_to(near(pen[0], q.x), near(pen[1], q.y), near(p.x, q.x), near(p.y, q.y), p.x, p.y);
                pen = [p.x, p.y];
            }
            PathSegment::CubicTo(a, b, p) => {
                c.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y);
                pen = [p.x, p.y];
            }
            PathSegment::Close => {
                c.close_path();
            }
        }
    }
}

fn path(c: &mut Content, segs: &[Seg]) {
    for seg in segs {
        match *seg {
            Seg::Move(p) => c.move_to(p.x as f32, p.y as f32),
            Seg::Line(p) => c.line_to(p.x as f32, p.y as f32),
            Seg::Cubic(a, b, p) => {
                c.cubic_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32, p.x as f32, p.y as f32)
            }
            Seg::Close => c.close_path(),
        };
    }
}

/// A rectangle with round corners; an endless radius makes an ellipse.
fn rounded(c: &mut Content, r: Rect, radius: f64) {
    let (rx, ry) = (radius.min(r.width / 2.), radius.min(r.height / 2.));
    let (hx, hy) = (rx * (1. - ROUND), ry * (1. - ROUND));
    let (left, top, right, bottom) = (r.x, r.y, r.x + r.width, r.y + r.height);
    let to = |x: f64, y: f64| (x as f32, y as f32);
    // The corners in turn, clockwise from the top right.
    let turns = [
        ([right - hx, top, right, top + hy, right, top + ry], to(right, bottom - ry)),
        ([right, bottom - hy, right - hx, bottom, right - rx, bottom], to(left + rx, bottom)),
        ([left + hx, bottom, left, bottom - hy, left, bottom - ry], to(left, top + ry)),
        ([left, top + hy, left + hx, top, left + rx, top], to(right - rx, top)),
    ];
    c.move_to((left + rx) as f32, top as f32).line_to((right - rx) as f32, top as f32);
    for (curve, (x, y)) in turns {
        let [x1, y1, x2, y2, x3, y3] = curve.map(|n| n as f32);
        c.cubic_to(x1, y1, x2, y2, x3, y3).line_to(x, y);
    }
    c.close_path();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::Unit,
        labels::{self, Fields, Job, JobOptions, Kind, LabelScope, Stock},
    };

    fn has(bytes: &[u8], text: &str) -> bool {
        bytes.windows(text.len()).any(|w| w == text.as_bytes())
    }

    #[test]
    fn labels_are_vectors_at_their_true_size_and_do_not_scale() {
        let d = crate::testing::office();
        let fields = Fields { qr: true, ..Fields::default() };
        let items = labels::labels(&d, Kind::Devices, &LabelScope::All, fields, false);
        let job = Job::new(&items, JobOptions::new(Stock::Sheet(labels::sheets()[0])));
        let pdf = labels::pdf(&d, &job).unwrap().bytes;
        assert!(has(&pdf, "/PrintScaling /None") && !has(&pdf, "/Image"));
        assert!(has(&pdf, "/MediaBox [0 0 595.2756 841.8898]") || has(&pdf, "/MediaBox [0 0 595.27"));
    }

    /// Emoji on Windows are such letters. As outlines they came out black, and as large as a page.
    #[test]
    fn letters_of_coloured_shapes_are_pictures_in_their_place() {
        let page = |text: &str| {
            let mut page = Drawing {
                unit: Unit::Point,
                view: Rect { x: 0., y: 0., width: 200., height: 100. },
                ..Drawing::default()
            };
            page.text(Text::new(50., 50., 10., text));
            page
        };
        for (letter, left, right) in
            [("\u{10fff0}", [230, 26, 26], [230, 26, 26]), ("\u{10fff1}", [230, 26, 26], [26, 51, 230])]
        {
            let mut writer = Writer::default();
            let mut content = Content::new();
            let t = Text::new(50., 50., 10., format!("sw {letter}"));
            writer.text(&mut content, &t);
            assert_eq!(writer.images.len(), 1);
            let pixels = writer.images.values().next().unwrap().1.as_ref().unwrap();
            assert!(pixels.height > 200, "sharp enough for paper: {}", pixels.height);
            // The letter begins a fifth of its size from the left and stands on its line.
            let at = |across: f64| {
                let n =
                    (pixels.height / 2 * pixels.width) as usize + (f64::from(pixels.width) * across) as usize;
                <[u8; 3]>::try_from(&pixels.rgb[n * 3..n * 3 + 3]).unwrap()
            };
            let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 25);
            assert!(near(at(0.17), left) && near(at(0.83), right), "{:?} {:?}", at(0.17), at(0.83));
            let pdf = write(&[page(&t.text)], &Meta { title: "a", true_size: false });
            assert!(has(&pdf, "/Subtype /Image"));
        }
    }

    #[test]
    fn text_is_text_and_a_model_is_stored_once() {
        let mut page = Drawing {
            unit: Unit::Point,
            view: Rect { x: 0., y: 0., width: 200., height: 100. },
            ..Drawing::default()
        };
        page.symbols
            .insert("box", std::rc::Rc::new(vec![Item::rect(0., 0., 9., 9., 2., Paint::fill([1, 2, 3]))]));
        for x in [0., 20.] {
            page.push(Item::Use { symbol: "box", x, y: 0., scale: 1. });
        }
        page.text(Text::new(5., 50., 10., "sw-01"));
        let pdf = write(&[page.clone(), page], &Meta { title: "a\nb", true_size: false });
        assert!(has(&pdf, "/ToUnicode") && has(&pdf, "NEXMAP+Geist-Regular") && has(&pdf, "/Count 2"));
        assert_eq!(pdf.windows(5).filter(|w| w == b"/Form").count(), 1);
        assert!(has(&pdf, "/Title (a b)") && !has(&pdf, "/JavaScript"));
    }
}

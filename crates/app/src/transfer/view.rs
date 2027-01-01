//! The middle of the export window: what the file will hold.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_export::{document::Section, labels::Sheet, pages::PageInfo};
use nexmap_plan::redact::{Dropped, Unknown};

use super::{
    bits::{fitted, icon_button, key, mono, nothing, quiet, scrolls, toggle},
    export::ExportWindow,
    formats::{ConfigRow, Drawn, Ground, Kind, Reach, Shown, View, page_count},
    save::count,
};
use crate::{
    assets::icon,
    logo,
    pictures::Small,
    theme::{MONO, SANS, Signal},
    ui::{Tone, eyebrow},
};

const ROW: f32 = 28.;
/// Parts of a document and rows of a table that are shown before it is saved.
const PARTS: usize = 80;
const PART_ROWS: usize = 12;

/// Paints a picture as large as fits, on whatever it lies on.
struct Easel {
    shown: Shown,
    image: Arc<RenderImage>,
    paper: Option<f32>,
    /// See-through, so a pattern shows behind it.
    clear: bool,
    /// The picture is the whole page, margins and all.
    whole: bool,
    edge: Hsla,
    check: Hsla,
}

impl Easel {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) -> Bounds<Pixels> {
        let mut room = bounds;
        if let Some(share) = self.paper {
            room = fitted(bounds, share * 1000., 1000.);
            window.paint_quad(quad(room, px(2.), rgb(0xffffff), px(1.), self.edge, BorderStyle::Solid));
            let margin = room.size.width.min(room.size.height) * if self.whole { 0. } else { 0.05 };
            room = Bounds::new(
                room.origin + point(margin, margin),
                size(room.size.width - margin * 2., room.size.height - margin * 2.),
            );
        }
        let place = fitted(room, self.shown.width, self.shown.height);
        if self.clear && self.paper.is_none() {
            self.checks(place, window);
        }
        let _ = window.paint_image(place, place, Corners::default(), self.image.clone(), 0, false);
        if self.paper.is_none() {
            window.paint_quad(outline(place, self.edge, BorderStyle::Solid));
        }
        place
    }

    /// Squares behind a picture without a ground.
    fn checks(&self, place: Bounds<Pixels>, window: &mut Window) {
        const SIDE: f32 = 10.;
        let (w, h) = (f32::from(place.size.width), f32::from(place.size.height));
        for row in 0..(h / SIDE).ceil() as usize {
            for column in (row % 2..(w / SIDE).ceil() as usize).step_by(2) {
                let (x, y) = (column as f32 * SIDE, row as f32 * SIDE);
                let square = size(px(SIDE.min(w - x)), px(SIDE.min(h - y)));
                window.paint_quad(fill(Bounds::new(place.origin + point(px(x), px(y)), square), self.check));
            }
        }
    }
}

/// The place of a label on its page, in millimetres.
pub fn slot(sheet: &Sheet, index: usize) -> (f64, f64) {
    (
        sheet.left + (index % sheet.columns) as f64 * sheet.pitch_x,
        sheet.top + (index / sheet.columns) as f64 * sheet.pitch_y,
    )
}

/// Which label is at a point on the page, in millimetres.
pub fn slot_at(sheet: &Sheet, x: f64, y: f64) -> Option<usize> {
    (0..sheet.columns * sheet.rows).find(|i| {
        let (left, top) = slot(sheet, *i);
        (left..left + sheet.width).contains(&x) && (top..top + sheet.height).contains(&y)
    })
}

impl ExportWindow {
    pub(super) fn render_shown(
        &mut self,
        view: View,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match view {
            View::Picture { shown, paper, caption, .. } => {
                let picture = self.render_picture(&shown, paper, window, cx);
                // Nothing to explain when the one page there is, is the one shown.
                let single = self.file().and_then(|f| page_count(f)) == Some(1);
                let explains = self.choices.kind == Kind::Floor;
                let caption = caption.filter(|_| explains || !single);
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().p_5().child(picture))
                    .children(
                        caption.map(|c| div().flex_none().px_5().pb_3().text_center().child(quiet(c, cx))),
                    )
                    .into_any_element()
            }
            View::Pages { shown, paper, pages, at, .. } => {
                let picture = self.render_picture(&shown, paper, window, cx);
                self.render_pages(picture, &pages, at, cx).into_any_element()
            }
            View::Document { outline, picture, logos } => {
                let picture = picture.and_then(|shown| self.painted(&shown, window, cx));
                {
                    let logo = logo::look(&logos, white(), (160., 40.), window, cx);
                    render_document(&outline, picture, logo.map(|(small, _)| small), cx)
                }
                .into_any_element()
            }
            View::Text(lines) => {
                let widest = widest(&lines);
                let list = uniform_list("export-text", lines.len(), move |range, _, _| {
                    range
                        .map(|i| {
                            let line = lines.get(i).cloned().unwrap_or_default();
                            div().h(px(18.)).px_5().whitespace_nowrap().child(mono(line))
                        })
                        .collect::<Vec<_>>()
                })
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(Some(widest));
                div().size_full().py_3().child(scrolls(list, &self.lines)).into_any_element()
            }
            View::Table { headings, rows, total } => {
                let table = self.render_table(headings, rows, total, cx);
                // Nobody can tell by the rows that they are only of one rack.
                let only = match self.choices.covers() {
                    _ if self.choices.kind != Kind::PartsList => None,
                    Reach::Rack(id) => self.design.racks.get(id.as_str()).map(|r| r.name.clone()),
                    Reach::Area(place) => Some(nexmap_rack::areas::name(&self.design, place.as_ref())),
                    _ => None,
                };
                let title = only.map(|name| {
                    div()
                        .debug_selector(|| "export-only".into())
                        .flex_none()
                        .px_3()
                        .pt_3()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Parts of {name} only"))
                });
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .children(title)
                    .child(div().flex_1().min_h_0().child(table))
                    .into_any_element()
            }
            View::Files(files) => render_files(files, cx).into_any_element(),
            View::Configs(rows) => self.render_configs(rows, window, cx).into_any_element(),
            View::Labels { shown, pages, total, per_page, next_free } => {
                self.render_labels(&shown, pages, total, per_page, next_free, window, cx).into_any_element()
            }
            View::SafeCopy { became, dropped, unknown, devices, pictures } => {
                let floors = self.small_pictures(&pictures, window, cx);
                self.render_safe(became, dropped, unknown, devices, floors, cx).into_any_element()
            }
            View::Nothing(title, hint) => nothing(Scene::EmptyCanvas, title, hint, cx).into_any_element(),
        }
    }

    /// A page of a PDF, with the way to the others and how large its names are on paper.
    fn render_pages(
        &self,
        picture: AnyElement,
        pages: &[PageInfo],
        at: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = pages.len();
        let page = pages.get(at);
        let title = page.map_or(String::new(), |p| p.title.clone());
        let size = |points: f64| {
            // Down, so that it never promises more than there is.
            if points < 1. { "less than 1 pt".to_owned() } else { format!("{} pt", points.floor()) }
        };
        let (tone, words) = match page.and_then(|p| Some((p.points?, p.is_too_small()))) {
            Some((points, true)) => {
                (Tone::Warning, format!("Names print at {}, too small to read", size(points)))
            }
            Some((points, false)) => (Tone::Good, format!("Names print at {}", size(points))),
            None => (Tone::Neutral, "Text prints at 8 pt".into()),
        };
        let small = pages.iter().filter(|p| p.is_too_small()).count();
        let others = (small > 0 && count > 1).then(|| {
            let what = if small == 1 { "One page is".to_owned() } else { format!("{small} pages are") };
            format!("{what} too small to read. Try larger paper, or split more finely.")
        });
        let next_small =
            pages.iter().enumerate().filter(|(_, p)| p.is_too_small()).map(|(i, _)| i).collect::<Vec<_>>();
        let next_small = next_small.iter().find(|i| **i > at).or(next_small.first()).copied();
        let turn = |id: &'static str, glyph, name: &'static str, to: Option<usize>| {
            use gpui_kit::component::Disableable as _;
            icon_button(id, glyph, name).disabled(to.is_none()).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(to) = to {
                        this.turn_to(to, cx);
                    }
                },
            ))
        };
        let (before, after) = (
            turn("pdf-before", Icon::ChevronLeft, "Page before", at.checked_sub(1)),
            turn("pdf-after", Icon::ChevronRight, "Next page", Some(at + 1).filter(|n| *n < count)),
        );
        let muted = cx.theme().muted_foreground;
        div()
            .id("pdf-pages")
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let to = match event.keystroke.key.as_str() {
                    "left" | "pageup" => at.saturating_sub(1),
                    "right" | "pagedown" => (at + 1).min(count.saturating_sub(1)),
                    "home" => 0,
                    "end" => count.saturating_sub(1),
                    _ => return,
                };
                this.turn_to(to, cx);
                cx.stop_propagation();
            }))
            .child(div().flex_1().min_h_0().px_5().pt_5().pb_3().child(picture))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .pb_2()
                    .child(
                        div().flex_1().min_w_0().child(div().text_sm().truncate().child(title)).child(
                            div()
                                .id("pdf-size")
                                .role(Role::Status)
                                .aria_label(words.clone())
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(div().flex_none().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                                .child(quiet(words, cx)),
                        ),
                    )
                    .when(count > 1, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_1()
                                .child(before)
                                .child(mono(format!("{} / {count}", at + 1)).text_color(muted))
                                .child(after),
                        )
                    }),
            )
            .children(others.map(|text| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pb_2()
                    .child(icon(Icon::Warning).size(px(14.)).text_color(Tone::Warning.colour(cx)))
                    .child(quiet(text, cx).flex_1().min_w_0())
                    .children(next_small.filter(|to| *to != at).map(|to| {
                        Button::new("pdf-small")
                            .ghost()
                            .xsmall()
                            .label("Show it")
                            .on_click(cx.listener(move |this, _, _, cx| this.turn_to(to, cx)))
                    }))
            }))
    }

    fn render_picture(
        &mut self,
        shown: &Shown,
        paper: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((shown, image)) = self.painted(shown, window, cx) else {
            return div().size_full().into_any_element();
        };
        let easel = Easel {
            shown,
            image,
            paper,
            // A page is on paper whatever is behind the drawing.
            clear: self.choices.kind != Kind::Pdf
                && self.choices.ground == Ground::Clear
                && self.choices.projection != Drawn::Blueprint,
            whole: match self.choices.kind {
                Kind::Pdf | Kind::InstallPacket => true,
                Kind::RackDrawing => self.choices.rack_picture == super::formats::RackPicture::Pdf,
                _ => false,
            },
            edge: cx.theme().border,
            check: cx.theme().muted,
        };
        div()
            .id("export-picture")
            .role(Role::Image)
            .aria_label(format!("Preview of {}", self.choices.kind.name()))
            .size_full()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        easel.paint(bounds, window);
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn render_table(
        &self,
        headings: Vec<SharedString>,
        rows: Arc<Vec<Vec<SharedString>>>,
        total: usize,
        cx: &App,
    ) -> impl IntoElement {
        let theme = cx.theme();
        // As wide as what is in it, within reason.
        let widths: Vec<f32> = headings
            .iter()
            .enumerate()
            .map(|(i, heading)| {
                let cells = rows.iter().take(60).filter_map(|r| r.get(i)).map(|c| c.chars().count());
                let most = cells.max().unwrap_or(0).max(heading.chars().count() + 1);
                let mark = rows.first().and_then(|r| r.get(i)).is_some_and(|c| swatch(c).is_some());
                (most as f32 * 7.4 + if mark { 42. } else { 24. }).clamp(56., 260.)
            })
            .collect();
        let whole: f32 = widths.iter().sum();
        let (line, shown) = (theme.table_row_border, rows.len());
        let cells = widths.clone();
        let list = uniform_list("export-rows", shown, move |range, _, _| {
            range
                .map(|i| {
                    let row = rows.get(i).cloned().unwrap_or_default();
                    div().w_full().flex().h(px(ROW)).items_center().border_b_1().border_color(line).children(
                        cells.iter().enumerate().map(|(i, width)| {
                            let text = row.get(i).cloned().unwrap_or_default();
                            let colour = swatch(&text);
                            div()
                                .w(px(*width))
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap_1p5()
                                .px_3()
                                .children(
                                    colour.map(|c| div().size(px(9.)).flex_none().rounded(px(2.)).bg(c)),
                                )
                                .child(mono(text).min_w_0().truncate())
                        }),
                    )
                })
                .collect::<Vec<_>>()
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().id("export-table").flex_1().min_h_0().overflow_x_scroll().child(
                    div()
                        .h_full()
                        .min_w_full()
                        .w(px(whole))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .h(px(32.))
                                .items_center()
                                .border_b_1()
                                .border_color(theme.border)
                                .children(headings.into_iter().zip(widths).map(|(heading, width)| {
                                    div()
                                        .w(px(width))
                                        .flex_none()
                                        .px_3()
                                        .child(eyebrow(heading.replace('_', " "), cx).truncate())
                                })),
                        )
                        .child(div().flex_1().min_h_0().child(scrolls(list, &self.lines))),
                ),
            )
            .when(total > shown, |el| {
                el.child(div().flex_none().px_4().py_2().child(quiet(
                    format!("The first {shown} are shown. The file has all {}.", count(total, "row", "rows")),
                    cx,
                )))
            })
    }

    fn render_configs(
        &mut self,
        rows: Arc<Vec<ConfigRow>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let here = self.config_index(&rows);
        let Some(row) = rows.get(here).cloned() else { return div() };
        let this = cx.entity().downgrade();
        let (muted, ring) = (theme.muted, theme.ring);
        let listed = rows.clone();
        let list = uniform_list("config-devices", rows.len(), move |range, _, cx| {
            range
                .filter_map(|i| {
                    let row = listed.get(i)?;
                    let (this, id, on) = (this.clone(), row.id.clone(), i == here);
                    let todos = row.todos.len();
                    let tone = if row.unsupported {
                        Tone::Neutral
                    } else if todos > 0 {
                        Tone::Warning
                    } else {
                        Tone::Good
                    };
                    let state = if row.unsupported {
                        "no syntax".to_owned()
                    } else if todos > 0 {
                        format!("{todos} to do")
                    } else {
                        "ready".to_owned()
                    };
                    let selector = format!("config-{}", row.name);
                    Some(
                        div().w_full().px_2().child(
                            div()
                                .id(key("config", &row.id))
                                .debug_selector(|| selector)
                                .role(Role::Button)
                                .aria_label(format!("{}, {state}", row.name))
                                .aria_selected(on)
                                .tab_index(0)
                                .h(px(44.))
                                .px_2()
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(transparent_black())
                                .cursor_pointer()
                                .when(on, |el| el.bg(muted))
                                .hover(|el| el.bg(muted))
                                .focus_visible(|el| el.border_color(ring))
                                .child(icon(row.icon).size(px(16.)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().text_sm().truncate().child(row.name.clone()))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_none()
                                                        .size(px(5.))
                                                        .rounded_full()
                                                        .bg(tone.colour(cx)),
                                                )
                                                .child(quiet(state, cx)),
                                        ),
                                )
                                .on_click(move |_, _, cx| {
                                    let _ = this.update(cx, |this, cx| {
                                        this.config = Some(id.clone());
                                        this.lines.scroll_to_item(0, ScrollStrategy::Top);
                                        cx.notify();
                                    });
                                }),
                        ),
                    )
                })
                .collect::<Vec<_>>()
        });
        let lines: Arc<Vec<SharedString>> =
            Arc::new(row.text.lines().map(|l| SharedString::from(l.to_owned())).collect());
        let widest = widest(&lines);
        let (dim, todo) = (theme.muted_foreground, Signal::of(cx).warning);
        let text = uniform_list("config-text", lines.len(), move |range, _, _| {
            range
                .map(|i| {
                    let line = lines.get(i).cloned().unwrap_or_default();
                    let start = line.trim_start();
                    let comment = ['!', '#', '/'].iter().any(|c| start.starts_with(*c));
                    let needs = line.contains("TODO:");
                    div()
                        .flex()
                        .h(px(19.))
                        .items_center()
                        .child(
                            div()
                                .w(px(44.))
                                .pr_3()
                                .flex_none()
                                .text_right()
                                .child(mono((i + 1).to_string()).text_color(dim.opacity(0.6))),
                        )
                        .child(
                            mono(line)
                                .whitespace_nowrap()
                                .when(comment, |el| el.text_color(dim))
                                .when(needs, |el| el.text_color(todo)),
                        )
                })
                .collect::<Vec<_>>()
        })
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .with_width_from_item(Some(widest));
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .w(px(if window.viewport_size().width < px(1000.) { 148. } else { 196. }))
                    .flex_none()
                    .py_2()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(scrolls(list, &self.list)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .h(px(40.))
                            .pl_4()
                            .pr_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(mono(row.file_name.clone()).flex_1().min_w_0().truncate())
                            .child(
                                Button::new("config-copy")
                                    .ghost()
                                    .small()
                                    .icon(icon(Icon::Copy).size(px(14.)))
                                    .label("Copy")
                                    .on_click(cx.listener({
                                        let (text, name) = (row.text.clone(), row.name.clone());
                                        move |this, _, _, cx| this.copy_config(&text, &name, cx)
                                    })),
                            )
                            .child(
                                Button::new("config-save")
                                    .ghost()
                                    .small()
                                    .label("Save…")
                                    .accessibility_label("Save this config")
                                    .on_click(cx.listener(move |this, _, _, cx| this.save_config(&row, cx))),
                            ),
                    )
                    .child(div().flex_1().min_h_0().py_2().child(scrolls(text, &self.lines))),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_labels(
        &mut self,
        shown: &Shown,
        pages: usize,
        total: usize,
        per_page: usize,
        next_free: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some((shown, image)) = self.painted(shown, window, cx) else { return div() };
        let page = self.choices.label.page.min(pages.saturating_sub(1));
        let sheet = self.choices.label.sheet();
        let first = page == 0;
        let (theme, spark) = (cx.theme(), Signal::of(cx).spark);
        let easel = Easel {
            shown,
            image,
            paper: None,
            clear: false,
            whole: false,
            edge: theme.border,
            check: theme.muted,
        };
        let (start, over, place) = (self.choices.label.start, self.over, self.sheet.clone());
        let ring = self.sheet_focus.is_focused(window) && window.last_input_was_keyboard();
        let focus_ring = theme.ring;
        let paint = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let page = easel.paint(bounds, window);
                place.set(page);
                let Some(sheet) = sheet else { return };
                let unit = f32::from(page.size.width) / sheet.page.millimetres().0 as f32;
                for index in 0..sheet.columns * sheet.rows {
                    let (x, y) = slot(&sheet, index);
                    let at = page.origin + point(px(x as f32 * unit), px(y as f32 * unit));
                    let label =
                        Bounds::new(at, size(px(sheet.width as f32 * unit), px(sheet.height as f32 * unit)));
                    if first && index + 1 < start {
                        // Already peeled off.
                        window.paint_quad(fill(label, rgb(0xe4e4e4)));
                    }
                    let live = first && (Some(index) == over || index + 1 == start);
                    let edge: Hsla = if live { spark } else { rgb(0xdedede).into() };
                    window.paint_quad(quad(
                        label,
                        px(1.5),
                        transparent_black(),
                        if live { px(1.5) } else { px(0.5) },
                        edge,
                        BorderStyle::Solid,
                    ));
                }
                if ring {
                    window.paint_quad(outline(page.dilate(px(3.)), focus_ring, BorderStyle::Solid));
                }
            },
        )
        .size_full();
        let hint = match (sheet, first) {
            (Some(_), true) => "Click the first free label on a part-used sheet.",
            (Some(_), false) => "Later sheets start at the first label.",
            (None, _) => "Tape is cut to the length of each label.",
        };
        let what = [
            Some(count(total, "label", "labels")),
            sheet.is_some().then(|| format!("{per_page} to a sheet")),
            next_free.map(|n| format!("label {n} is the next free one")),
        ];
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("label-sheet")
                    .debug_selector(|| "label-sheet".into())
                    .role(Role::Image)
                    .aria_label(format!(
                        "Sheet {} of {pages}. Labels start at place {start}. Arrow keys move the start.",
                        page + 1
                    ))
                    .track_focus(&self.sheet_focus)
                    .flex_1()
                    .min_h_0()
                    .p_5()
                    .when(sheet.is_some() && first, |el| {
                        el.cursor_pointer()
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                let over = this.label_at(event.position);
                                if this.over != over {
                                    this.over = over;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                if let Some(index) = this.label_at(event.position()) {
                                    this.start_at(index as isize + 1, cx);
                                }
                            }))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                                let Some(sheet) = this.choices.label.sheet() else { return };
                                let by = match event.keystroke.key.as_str() {
                                    "left" => -1,
                                    "right" => 1,
                                    "up" => -(sheet.columns as isize),
                                    "down" => sheet.columns as isize,
                                    _ => return,
                                };
                                this.start_at(this.choices.label.start as isize + by, cx);
                                cx.stop_propagation();
                            }))
                    })
                    .child(paint),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pb_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(quiet(hint, cx))
                            .child(quiet(what.into_iter().flatten().collect::<Vec<_>>().join("  ·  "), cx)),
                    )
                    .when(pages > 1, |el| {
                        let turn = |id: &'static str, glyph, name: &'static str, to: Option<usize>| {
                            use gpui_kit::component::Disableable as _;
                            icon_button(id, glyph, name).disabled(to.is_none()).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(to) = to {
                                        this.set(cx, |c| c.label.page = to);
                                    }
                                },
                            ))
                        };
                        el.child(turn(
                            "page-before",
                            Icon::ChevronLeft,
                            "Previous sheet",
                            page.checked_sub(1),
                        ))
                        .child(mono(format!("{} / {pages}", page + 1)))
                        .child(turn(
                            "page-after",
                            Icon::ChevronRight,
                            "Next sheet",
                            Some(page + 1).filter(|n| *n < pages),
                        ))
                    }),
            )
    }

    fn label_at(&self, at: Point<Pixels>) -> Option<usize> {
        let (page, sheet) = (self.sheet.get(), self.choices.label.sheet()?);
        let unit = f64::from(f32::from(page.size.width)) / sheet.page.millimetres().0;
        if unit <= 0. {
            return None;
        }
        let from = at - page.origin;
        slot_at(&sheet, f64::from(f32::from(from.x)) / unit, f64::from(f32::from(from.y)) / unit)
    }

    /// Starts printing at a label, counted from 1.
    pub fn start_at(&mut self, label: isize, cx: &mut Context<Self>) {
        let Some(sheet) = self.choices.label.sheet() else { return };
        let most = (sheet.columns * sheet.rows) as isize;
        if (1..=most).contains(&label) {
            self.set(cx, |c| {
                c.label.start = label as usize;
                c.label.page = 0;
            });
        }
    }

    fn render_safe(
        &self,
        became: Vec<(SharedString, SharedString)>,
        dropped: Dropped,
        unknown: Vec<Unknown>,
        devices: usize,
        floors: Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let logo = self.design.has_logo().then(|| "The logo and the name of the organisation".to_owned());
        let mut left_out: Vec<String> = logo.into_iter().collect();
        left_out.extend([
            "Serial numbers, asset tags and owners".to_owned(),
            "Circuit IDs, VLAN names and descriptions".to_owned(),
        ]);
        let chosen = nexmap_rack::kinds::of(&self.design, &self.choices.leave_out).len();
        for (n, one, many) in [
            (chosen, "device of a kind you chose", "devices of the kinds you chose"),
            (dropped.notes, "note", "notes"),
            (dropped.pictures, "picture", "pictures"),
            (dropped.rules, "rule", "rules"),
            (dropped.services, "service", "services"),
            (dropped.hosts, "host", "hosts"),
            (dropped.people, "person or team", "people and teams"),
            (dropped.floor_plans, "floor plan", "floor plans"),
            (dropped.floor_pictures, "picture of a floor", "pictures of floors"),
            (dropped.purchases, "line of what to buy", "lines of what to buy"),
            (
                dropped.vlan_lists,
                "VLAN field of a cable with other words in it",
                "VLAN fields of cables with other words in them",
            ),
            (dropped.addresses, "address, as its range is full", "addresses, as their ranges are full"),
            (dropped.unknown, "object from a newer NexMap", "objects from a newer NexMap"),
        ] {
            if n > 0 {
                left_out.push(count(n, one, many));
            }
        }
        if !self.choices.keep_hardware {
            left_out.push("Makers and models, and what is built in".into());
        }
        let replaced = vec![
            "The project's name".to_owned(),
            "Names of devices, racks, places and zones".to_owned(),
            "Names of ports that say more than which one it is, such as \u{201c}Till Anna\u{201d}: they become \u{201c}port 3\u{201d}".to_owned(),
            "Every address, its last number too (in a small range it can come out the same), also as the name of a port. What shared a subnet still does"
                .to_owned(),
        ];
        let mut stays = vec![
            "The layout and the cabling".to_owned(),
            "Usual port names, VLAN numbers and speeds".to_owned(),
        ];
        if self.choices.keep_hardware {
            stays.push("Makers and models that NexMap knows, and what kinds of parts are built in".into());
        }
        if self.choices.keep_floors {
            let of = |n: usize| {
                count(n, "floor plan, and where things stand", "floor plans, and where things stand")
            };
            let all = self.design.floor_plans.len();
            if all > 0 {
                stays.push(of(all));
            }
            let pictures = self.design.floor_plans.iter().filter(|p| p.picture.is_some()).count();
            let kept = pictures.saturating_sub(dropped.floor_pictures);
            if self.choices.keep_floor_pictures && kept > 0 {
                stays.push(count(
                    kept,
                    "picture of a floor, only what is shown",
                    "pictures of floors, only what is shown",
                ));
            }
        }
        let list = |title: &'static str, glyph: Icon, tone: Tone, lines: Vec<String>| {
            div().flex_1().min_w(px(150.)).flex().flex_col().gap_2().child(eyebrow(title, cx)).children(
                lines.into_iter().map(|line| {
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .text_sm()
                        .child(icon(glyph).size(px(13.)).mt(px(3.)).flex_none().text_color(tone.colour(cx)))
                        .child(div().min_w_0().child(line))
                }),
            )
        };
        let more = devices.saturating_sub(became.len());
        div().id("safe-copy").size_full().child(
            div().size_full().overflow_y_scrollbar().child(
                div()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_5()
                            .child(list("Replaced", Icon::Refresh, Tone::Info, replaced))
                            .child(list("Left out", Icon::Minus, Tone::Warning, left_out))
                            .child(list("Stays", Icon::Check, Tone::Good, stays)),
                    )
                    .when(!floors.is_empty(), |el| {
                        el.child(
                            div()
                                .debug_selector(|| "copy-floors".into())
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(eyebrow("Pictures of floors, as they go out", cx))
                                .child(quiet("Whatever you can read here, others can too.", cx))
                                .children(floors),
                        )
                    })
                    .when(!unknown.is_empty(), |el| el.child(self.render_unknown(unknown, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .pb_2()
                                    .border_b_1()
                                    .border_color(theme.border)
                                    .child(eyebrow("In your design", cx).flex_1())
                                    .child(eyebrow("In the copy", cx).flex_1()),
                            )
                            .children(became.into_iter().map(|(from, to)| {
                                div()
                                    .flex()
                                    .py_1p5()
                                    .border_b_1()
                                    .border_color(theme.table_row_border)
                                    .child(mono(from).flex_1().min_w_0().truncate())
                                    .child(mono(to).flex_1().min_w_0().truncate())
                            }))
                            .when(more > 0, |el| {
                                el.child(div().pt_2().child(quiet(
                                    format!("And {}.", count(more, "more device", "more devices")),
                                    cx,
                                )))
                            }),
                    ),
            ),
        )
    }

    /// Words about gear that could hold anything. A person looks at them and says which may go.
    fn render_unknown(&self, unknown: Vec<Unknown>, cx: &Context<Self>) -> impl IntoElement {
        let kept = &self.choices.keep_words;
        let own = |u: &Unknown| u.text.to_lowercase();
        let out = unknown.iter().filter(|u| !kept.contains(&own(u))).count();
        let title = match out {
            0 => "All makers, models and parts go along, also those that NexMap does not know.".to_owned(),
            1 => "1 maker, model or part is not known to NexMap and is left out.".to_owned(),
            n => format!("{n} makers, models and parts are not known to NexMap and are left out."),
        };
        let all: Vec<String> = unknown.iter().map(own).collect();
        let every = Self::pick(cx, move |c, on: bool| {
            c.keep_words = if on { all.iter().cloned().collect() } else { Default::default() };
        });
        let rows = unknown.into_iter().enumerate().map(|(i, u)| {
            let word = own(&u);
            let on = kept.contains(&word);
            let choose = Self::pick(cx, move |c, on: bool| {
                if on {
                    c.keep_words.insert(word.clone())
                } else {
                    c.keep_words.remove(&word)
                };
            });
            div()
                .py_1()
                .border_b_1()
                .border_color(cx.theme().table_row_border)
                .child(toggle(format!("keep-word-{i}"), u.text, on, cx, choose))
                .children(u.tells.map(|what| quiet(format!("It seems to hold {what}."), cx)))
        });
        div()
            .debug_selector(|| "unknown-gear".into())
            .flex()
            .flex_col()
            .gap_1()
            .child(eyebrow("Words about your gear", cx))
            .child(div().text_sm().child(title))
            .child(quiet("Anything can be written there, such as a name. Switch on what may be seen.", cx))
            .child(toggle("keep-words", "All of them", out == 0, cx, every))
            .children(rows)
    }

    pub(super) fn config_index(&self, rows: &[ConfigRow]) -> usize {
        self.config.as_ref().and_then(|id| rows.iter().position(|r| r.id == *id)).unwrap_or(0)
    }

    pub(super) fn config_shown(&self) -> Option<ConfigRow> {
        match self.view()? {
            View::Configs(rows) if self.choices.kind == Kind::Configs => {
                rows.get(self.config_index(rows)).cloned()
            }
            _ => None,
        }
    }
}

/// The line that sets how far a list scrolls sideways.
fn widest(lines: &[SharedString]) -> usize {
    lines.iter().enumerate().max_by_key(|(_, l)| l.chars().count()).map_or(0, |(i, _)| i)
}

/// The colour a cell names, when it is one.
fn swatch(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    u32::from_str_radix(digits, 16).ok().map(rgb)
}

fn render_files(files: Vec<(SharedString, SharedString)>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div().id("package-files").size_full().child(
        div().size_full().overflow_y_scrollbar().child(
            div()
                .p_5()
                .flex()
                .flex_col()
                .child(
                    div()
                        .pb_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(eyebrow("What is in the package", cx)),
                )
                .children(files.into_iter().map(|(name, about)| {
                    let glyph = if name.ends_with('/') { Icon::Folder } else { Icon::File };
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .py_2()
                        .border_b_1()
                        .border_color(theme.table_row_border)
                        .child(icon(glyph).size(px(15.)).flex_none().text_color(theme.muted_foreground))
                        .child(mono(name).w(px(190.)).flex_none())
                        .child(quiet(about, cx).flex_1().min_w_0())
                })),
        ),
    )
}

/// The document as it will read, on paper whatever the theme.
fn render_document(
    outline: &nexmap_export::document::Outline,
    picture: Option<(Shown, Arc<RenderImage>)>,
    logo: Option<Small>,
    cx: &App,
) -> impl IntoElement {
    let (ink, muted, rule) = (rgb(0x141414), rgb(0x737373), rgb(0xe6e6e6));
    let mut parts: Vec<AnyElement> = Vec::new();
    let mut waiting: Vec<(usize, &Section)> = outline.sections.iter().rev().map(|s| (0, s)).collect();
    let mut left = 0;
    while let Some((depth, section)) = waiting.pop() {
        if parts.len() >= PARTS {
            left += 1;
            continue;
        }
        waiting.extend(section.sections.iter().rev().map(|s| (depth + 1, s)));
        let figures = (!section.figures.is_empty()).then(|| {
            div().flex().flex_wrap().gap_5().children(section.figures.iter().take(8).map(|(value, what)| {
                div()
                    .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(value.clone()))
                    .child(div().text_xs().text_color(muted).child(what.clone()))
            }))
        });
        let table = section.table.as_ref().map(|table| {
            // More columns than this would be too narrow to read here.
            let columns = table.columns.len().min(6);
            let rest = table.rows.len().saturating_sub(PART_ROWS);
            let row = |cells: &[String], head: bool| {
                div()
                    .flex()
                    .gap_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rule)
                    .when(head, |el| el.text_color(muted))
                    .children(cells.iter().take(columns).map(|cell| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(10.5))
                            .when(head, |el| el.font_family(MONO))
                            .child(SharedString::from(cell.lines().next().unwrap_or_default().to_owned()))
                    }))
            };
            div()
                .flex()
                .flex_col()
                .child(row(&table.columns, true))
                .children(table.rows.iter().take(PART_ROWS).map(|cells| row(cells, false)))
                .when(rest > 0, |el| {
                    el.child(
                        div()
                            .pt_1()
                            .text_size(px(10.5))
                            .text_color(muted)
                            .child(format!("and {}", count(rest, "more row", "more rows"))),
                    )
                })
        });
        parts.push(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(if depth == 0 { 15. } else { 12.5 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(section.title.clone()),
                )
                .when(!section.intro.is_empty(), |el| {
                    el.child(div().text_xs().text_color(muted).child(section.intro.clone()))
                })
                .children(figures)
                .children(
                    section
                        .paragraphs
                        .iter()
                        .take(4)
                        .map(|p| div().text_xs().line_height(px(18.)).child(p.clone())),
                )
                .children(section.bullets.iter().take(PART_ROWS).map(|b| {
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .line_height(px(18.))
                        .child("•")
                        .child(div().min_w_0().child(b.clone()))
                }))
                .children(table)
                .into_any_element(),
        );
    }
    let picture = picture.map(|(shown, image)| {
        div().w_full().h(px(260.)).border_1().border_color(rule).rounded(px(3.)).p_2().child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let place = fitted(bounds, shown.width, shown.height);
                    let _ = window.paint_image(place, place, Corners::default(), image.clone(), 0, false);
                },
            )
            .size_full(),
        )
    });
    div().id("export-document").size_full().bg(cx.theme().muted).child(
        div().size_full().overflow_y_scrollbar().child(
            div().p_5().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(px(660.))
                    .p_8()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .bg(rgb(0xffffff))
                    .text_color(ink)
                    .font_family(SANS)
                    .border_1()
                    .border_color(cx.theme().border)
                    .rounded(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .line_height(px(28.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(outline.title.clone()),
                                    )
                                    .child(div().text_xs().text_color(muted).child(outline.subtitle.clone())),
                            )
                            .children(logo.map(|logo| logo.draw())),
                    )
                    .children(picture)
                    .children(parts)
                    .when(left > 0, |el| {
                        el.child(
                            div().text_xs().text_color(muted).child(format!(
                                "{} in the file.",
                                count(left, "more part is", "more parts are")
                            )),
                        )
                    }),
            ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use nexmap_export::labels::sheets;

    use super::{slot, slot_at};

    #[test]
    fn a_click_finds_the_label_under_it_and_none_in_the_margins() {
        for sheet in sheets() {
            for index in [0, 1, sheet.columns, sheet.columns * sheet.rows - 1] {
                let (x, y) = slot(sheet, index);
                assert_eq!(slot_at(sheet, x + sheet.width / 2., y + sheet.height / 2.), Some(index));
            }
            assert_eq!(slot_at(sheet, 1., 1.), None);
        }
    }
}

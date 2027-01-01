//! The choices each kind of export has.

use std::{collections::HashSet, sync::Arc};

use gpui_kit::{
    component::{ActiveTheme as _, Disableable as _, Sizable as _, button::Button, input::Input},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_export::{
    Export,
    config::Syntax,
    floors,
    labels::{self, Fields, SheetSize, Style},
    package,
    pages::Pages,
    racks::leaves_out,
    sheet::Paper,
};
use nexmap_ground::plans;
use nexmap_model::{
    DeviceType, Document, Id, LocationKind, ObjectContent, Spot, SpotKind, SpotThing, left_out, look_like,
};
use nexmap_plan::{
    colour::ColourBy,
    sites::{Level, is_site_zone},
};
use nexmap_rack::kinds::{self, Kinds};
use nexmap_running::plan::Arranged;

use super::{
    bits::{field, menu, mono, quiet, remark, resting, segments, stepper, toggle},
    export::{ExportEvent, ExportWindow},
    formats::{
        Choices, ConfigRow, Cut, Drawn, Ground, Kind, LabelChoices, Picture, RackPicture, Reach,
        SHEET_PAPERS, Sealed, StockPick, View, rack_only, racked,
    },
    save::count,
};
use crate::{
    rack::there::{self, Pick},
    ui::{Tone, eyebrow},
};

/// Lines that look like passwords and are named one by one.
const SECRETS: usize = 5;

/// Something a label can carry: its id, its name, and where it is switched.
type Printed = (&'static str, &'static str, fn(&mut Fields) -> &mut bool);

/// A rack in a list of other things. Most have a name that says so already, such as "Rack 1".
fn rack_named(name: &SharedString) -> SharedString {
    let says_so = name.split(|c: char| !c.is_alphanumeric()).any(|word| word.eq_ignore_ascii_case("rack"));
    if says_so { name.clone() } else { format!("Rack {name}").into() }
}

/// How many texts and pictures somebody put on the diagram. Zones that tidying drew say a place, which
/// goes with the names.
fn on_drawing(design: &Document, choices: &Choices) -> (usize, usize) {
    let own = design
        .objects
        .iter()
        .filter(|o| o.is_on_diagram() && !is_site_zone(&o.id) && choices.draws(design, &o.id, &o.layer_id));
    own.fold((0, 0), |(texts, pictures), o| match &o.content {
        ObjectContent::Text { role: None, .. } => (texts + 1, pictures),
        ObjectContent::Shape { label: Some(label), .. } if !label.trim().is_empty() => (texts + 1, pictures),
        ObjectContent::Image { .. } => (texts, pictures + 1),
        _ => (texts, pictures),
    })
}

/// How many notes somebody wrote beside racks. A title block and a legend are ours.
fn rack_texts(design: &Document) -> usize {
    let own = |o: &&nexmap_model::CanvasObject| {
        matches!(&o.content, ObjectContent::Text { role: None, rack_scope: Some(_), .. })
    };
    design.objects.iter().filter(own).count()
}

impl ExportWindow {
    pub(super) fn render_options(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let kind = self.choices.kind;
        if kind == Kind::Labels && self.choices.label.stock == StockPick::Own {
            self.ensure_own(window, cx);
        }
        if kind == Kind::Sheet {
            self.ensure_help(window, cx);
        }
        out.extend(self.along_option(cx));
        let c = &self.choices;
        // From the racks one gets the racks. Whoever wants it all is told where that is.
        if matches!(kind, Kind::RackDrawing | Kind::InstallPacket)
            && (self.design.is_drawn() || !self.design.services.is_empty())
        {
            let own = div()
                .debug_selector(|| "export-racks-only".into())
                .flex()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(quiet("Only the racks are in it. The Sheet has the network and what runs on it.", cx))
                .child(
                    Button::new("export-whole")
                        .debug_selector(|| "export-whole".into())
                        .outline()
                        .small()
                        .label("Take the whole design")
                        .on_click(cx.listener(|this, _, _, cx| this.choose(Kind::Sheet, cx))),
                );
            out.push(field("What is in it", own, cx).into_any_element());
        }
        // These tell of the whole design, so nobody would miss the floors before it is handed over.
        let whole = matches!(kind, Kind::Pdf | Kind::Viewer | Kind::Documentation | Kind::Sheet);
        if whole && !self.design.floor_plans.is_empty() {
            let own = div()
                .debug_selector(|| "export-no-floors".into())
                .flex()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(quiet("The floor plans are not in it. They have a file of their own.", cx))
                .child(
                    Button::new("export-floors")
                        .debug_selector(|| "export-floors".into())
                        .outline()
                        .small()
                        .label("Take the floor plans")
                        .on_click(cx.listener(|this, _, _, cx| this.choose(Kind::Floor, cx))),
                );
            out.push(field("What is in it", own, cx).into_any_element());
        }
        if self.is_example {
            let words = "The addresses in it are those of the example, and not yours.";
            let own = div()
                .debug_selector(|| "export-example".into())
                .flex()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(remark(Tone::Warning, words, cx).w_full())
                .child(
                    Button::new("export-take-out")
                        .debug_selector(|| "export-take-out".into())
                        .outline()
                        .small()
                        .label("Take them out of the design")
                        .on_click(cx.listener(|this, _, _, cx| this.take_out_examples(cx))),
                );
            out.push(field("Addresses", own, cx).into_any_element());
        }
        let secrets = self.secrets();
        if !secrets.is_empty() {
            let choose = Self::pick(cx, |c, keep: bool| c.keep_secrets = keep);
            let shown = if self.all_secrets { secrets.len() } else { SECRETS };
            let more = secrets.len().saturating_sub(shown);
            let own = div()
                .debug_selector(|| "export-secrets".into())
                .flex()
                .flex_col()
                .gap_1p5()
                .child(if c.leaves_secrets() {
                    remark(Tone::Info, left_out(secrets.len()), cx)
                } else {
                    remark(Tone::Warning, look_like(secrets.len()), cx)
                })
                .children(secrets.iter().take(shown).map(|w| quiet(w.clone(), cx)))
                .when(more > 0, |el| {
                    el.child(
                        div().child(
                            Button::new("export-all-secrets")
                                .debug_selector(|| "export-all-secrets".into())
                                .outline()
                                .xsmall()
                                .label(format!("Show {more} more"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.all_secrets = true;
                                    cx.notify();
                                })),
                        ),
                    )
                })
                .child(toggle("keep-secrets", "Keep them in this export", !c.leaves_secrets(), cx, choose))
                .child(quiet("Your project stays as it is. Not every password can be recognised.", cx))
                .when(kind == Kind::Package && matches!(c.sealed, Sealed::Protected(_)), |el| {
                    let words = "The project file in the package has a password of its own. It goes along whole, with these lines in it.";
                    el.child(remark(Tone::Warning, words, cx))
                });
            out.push(field("Passwords", own, cx).into_any_element());
        }
        out.extend(self.buying_option(cx));
        if matches!(kind, Kind::PartsList | Kind::InstallPacket | Kind::Package) {
            out.push(self.there_option(cx));
        }
        let page = kind == Kind::Pdf
            || kind == Kind::InstallPacket
            || (matches!(kind, Kind::RackDrawing | Kind::Plan | Kind::Floor)
                && c.rack_picture == RackPicture::Pdf);
        match kind {
            Kind::Diagram => {
                let types = [(Picture::Png, "PNG"), (Picture::Jpg, "JPG"), (Picture::Svg, "SVG")];
                let choose = Self::pick(cx, |c, v| c.picture = v);
                out.push(
                    field("File type", segments("picture", "File type", &types, c.picture, cx, choose), cx)
                        .into_any_element(),
                );
            }
            Kind::RackDrawing | Kind::Plan | Kind::Floor | Kind::Sheet => {
                let types = [(RackPicture::Pdf, "PDF"), (RackPicture::Png, "PNG"), (RackPicture::Svg, "SVG")];
                let choose = Self::pick(cx, |c, v| c.rack_picture = v);
                out.push(
                    field(
                        "File type",
                        segments("rack-picture", "File type", &types, c.rack_picture, cx, choose),
                        cx,
                    )
                    .into_any_element(),
                );
            }
            Kind::InstallPacket => {
                let types = [(false, "PDF"), (true, "PNG")];
                let choose = Self::pick(cx, |c, v| c.packet_png = v);
                out.push(
                    field("File type", segments("packet", "File type", &types, c.packet_png, cx, choose), cx)
                        .into_any_element(),
                );
            }
            Kind::Documentation => {
                let types = [(false, "Web page"), (true, "Markdown")];
                let choose = Self::pick(cx, |c, v| c.markdown = v);
                out.push(
                    field("File type", segments("document", "File type", &types, c.markdown, cx, choose), cx)
                        .into_any_element(),
                );
            }
            _ => {}
        }
        if kind == Kind::Sheet {
            out.extend(self.render_help(cx));
        }
        if kind.reach() != Cut::Whole {
            out.push(self.render_reach(cx));
            let outside = c.outside(&self.design);
            if outside > 0 {
                let words = match outside {
                    1 => "1 thing of the project stands outside it, and is not in this file.".to_owned(),
                    n => format!("{n} things of the project stand outside it, and are not in this file."),
                };
                let own = div()
                    .debug_selector(|| "export-outside".into())
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_1p5()
                    .child(remark(Tone::Info, words, cx).w_full())
                    .child(
                        Button::new("export-everything")
                            .debug_selector(|| "export-everything".into())
                            .outline()
                            .small()
                            .label("Include everything")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.set(cx, |c| (c.reach, c.reach_as_open) = (Reach::All, false));
                            })),
                    );
                out.push(own.into_any_element());
            }
        }
        self.column_options(&mut out, cx);
        let drawn = match kind {
            Kind::Diagram | Kind::Pdf | Kind::Viewer | Kind::Package => true,
            Kind::Documentation => !c.markdown,
            _ => false,
        };
        if drawn {
            self.diagram_options(&mut out, cx);
            out.extend(self.rack_gear(cx));
            out.extend(self.hidden_things(cx));
            if self.has_lists() {
                out.push(quiet(self.lists_have_all(), cx).into_any_element());
            }
        }
        out.extend(self.hidden_gear(cx));
        if kind == Kind::Plan {
            self.plan_options(&mut out, cx);
        }
        if kind == Kind::Floor {
            self.one_floor_options(&mut out, cx);
        }
        if kind == Kind::Sheet {
            let choose = Self::pick(cx, |c, v| c.sheet_paper = v);
            let own = segments("sheet-paper", "Laid out for", &SHEET_PAPERS, c.sheet_paper, cx, choose);
            let words = |((_, name), n): (&(Paper, &str), &usize)| {
                format!("{name}: {n} {}", if *n == 1 { "page" } else { "pages" })
            };
            let counts: Vec<String> = SHEET_PAPERS.iter().zip(&self.sheet_pages).map(words).collect();
            let own = div().flex().flex_col().gap_1p5().child(own);
            let own = own.when(!counts.is_empty(), |el| el.child(quiet(counts.join(", "), cx)));
            // A3 is for a printer that few have at home.
            let at_home =
                SHEET_PAPERS.iter().zip(&self.sheet_pages).any(|((p, _), n)| *p == Paper::A4 && *n == 1);
            let own = own.when(at_home && c.sheet_paper == Paper::A3, |el| {
                el.child(quiet("It fits on A4, which most printers take.", cx))
            });
            out.push(field("Laid out for", own, cx).into_any_element());
            if c.rack_picture != RackPicture::Pdf {
                let grounds = [(Ground::White, "White"), (Ground::Dark, "Dark")];
                let now = if c.ground == Ground::Dark { Ground::Dark } else { Ground::White };
                let choose = Self::pick(cx, |c, v| c.ground = v);
                let own = segments("ground", "Background", &grounds, now, cx, choose);
                out.push(field("Background", own, cx).into_any_element());
            }
        }
        if kind == Kind::RackDrawing {
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(eyebrow("Show", cx))
                    .child(toggle("rear", "The back", c.rear, cx, Self::pick(cx, |c, v| c.rear = v)))
                    .child(toggle(
                        "rack-cables",
                        "Patch cables",
                        c.cables,
                        cx,
                        Self::pick(cx, |c, v| c.cables = v),
                    ))
                    .child(toggle("rack-names", "Names", c.names, cx, Self::pick(cx, |c, v| c.names = v)))
                    .children(as_last_words("rack-names-as-last", self.bare_as_last.1, cx))
                    .when(!c.names, |el| {
                        let words = match rack_texts(&self.design) {
                            0 => return el,
                            1 => "1 note beside a rack stays.".to_owned(),
                            n => format!("{n} notes beside the racks stay."),
                        };
                        el.child(quiet(words, cx))
                    })
                    .into_any_element(),
            );
        }
        if page || kind == Kind::Package {
            let papers = [(Paper::A4, "A4"), (Paper::A3, "A3"), (Paper::Letter, "Letter")];
            let choose = Self::pick(cx, |c, v| c.paper = v);
            out.push(
                field("Paper", segments("paper", "Paper", &papers, c.paper, cx, choose), cx)
                    .into_any_element(),
            );
            if kind == Kind::Floor {
                self.ratio_option(&mut out, cx);
            }
        }
        if kind == Kind::Pdf {
            let ways = [(true, "Landscape"), (false, "Portrait")];
            let choose = Self::pick(cx, |c, v| c.landscape = v);
            out.push(segments("way", "Orientation", &ways, c.landscape, cx, choose).into_any_element());
            let mut spreads: Vec<(Pages, SharedString)> = vec![
                (Pages::Auto, "Whatever reads best".into()),
                (Pages::One, "One page".into()),
                (Pages::Sheets, "Sheets with an index".into()),
                (Pages::Areas, "A page for each zone".into()),
            ];
            // A level that no place is of would split nothing.
            let has = |level: Level| {
                let kind = LocationKind::from(level.one());
                level == Level::Site || self.design.locations.iter().any(|l| l.kind == kind)
            };
            spreads.extend(Level::ALL.into_iter().filter(|l| has(*l)).map(|level| {
                (Pages::Sites(level), format!("Overview and a page for each {}", level.one()).into())
            }));
            spreads.push((Pages::Views, "Overview and a page for each saved view".into()));
            let choose = Self::pick(cx, |c, v| c.pages = v);
            out.push(
                field("Pages", menu("spread", "Pages", &c.pages, spreads, choose), cx).into_any_element(),
            );
        }
        let sized = (kind == Kind::Diagram && c.picture != Picture::Svg)
            || (matches!(kind, Kind::RackDrawing | Kind::Plan | Kind::Floor | Kind::Sheet)
                && c.rack_picture == RackPicture::Png)
            || (kind == Kind::InstallPacket && c.packet_png)
            || kind == Kind::Package;
        if sized {
            let sizes = [(1, "1×"), (2, "2×"), (3, "3×"), (4, "4×")];
            let choose = Self::pick(cx, |c, v| c.scale = v);
            let name = if kind == Kind::Package { "Size of the PNG" } else { "Size" };
            out.push(
                field(name, segments("scale", name, &sizes, c.scale, cx, choose), cx).into_any_element(),
            );
        }
        out.extend(self.logo_option(cx));
        match kind {
            Kind::Package => self.package_options(&mut out, cx),
            Kind::Labels => self.label_options(&mut out, cx),
            Kind::Configs => self.config_options(&mut out, cx),
            Kind::SafeCopy => {
                out.extend(self.as_before(cx));
                let kinds = self.kinds_option(|_| true, None, cx);
                out.extend(kinds.map(|own| field("Show", own, cx).into_any_element()));
                out.push(
                    toggle(
                        "keep-hardware",
                        "Keep makers and models",
                        c.keep_hardware,
                        cx,
                        Self::pick(cx, |c, v| c.keep_hardware = v),
                    )
                    .into_any_element(),
                );
                out.push(
                    quiet(
                        "And what is built in, such as disks. A vendor may need them. They also say which faults your gear has.",
                        cx,
                    )
                    .into_any_element(),
                );
                self.floor_options(&mut out, cx);
                out.push(
                    remark(
                        Tone::Warning,
                        "Someone who already knows your network may still recognise its shape.",
                        cx,
                    )
                    .into_any_element(),
                );
            }
            Kind::RackDrawing if c.cables && leaves_out(&self.design, racked(&c.covers())) => {
                let words = "Cables to other racks are not drawn. \
                    Under each rack it says how many go where, and the cable list has them.";
                out.push(quiet(words, cx).into_any_element());
            }
            Kind::InstallPacket | Kind::Cables | Kind::PowerCords | Kind::PartsList
                if c.covers() != Reach::All =>
            {
                let words = "Cables that leave it are included, with the far rack named.";
                out.push(quiet(words, cx).into_any_element());
            }
            _ => {}
        }
        out
    }

    /// What to do when something goes wrong, for whoever is there then.
    fn render_help(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ((id, written), input) = (self.help.as_ref()?, self.help_field.as_ref()?);
        let device = self.design.devices.get(id.as_str())?;
        let name = nexmap_engine::topology::display_name(device);
        let own = if *written {
            let words = format!("What to do, and whom to call, is on it. It stands in the notes of {name}.");
            div()
                .debug_selector(|| "export-help-done".into())
                .flex()
                .flex_col()
                .gap_1p5()
                .child(quiet(words, cx))
        } else {
            div()
                .debug_selector(|| "export-help".into())
                .flex()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(quiet("What to do, and whom to call? It goes on the sheet.", cx))
                .child(Input::new(input).small().aria_label("If something goes wrong"))
                .child(
                    Button::new("export-write-help")
                        .debug_selector(|| "export-write-help".into())
                        .outline()
                        .small()
                        .label("Write it on the sheet")
                        .disabled(input.read(cx).value().trim().is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.write_help(cx))),
                )
        };
        // Said where it is typed, as it is typed.
        let own = own.when(self.help_secret, |el| {
            let (tone, words) = if self.choices.leaves_secrets() {
                (Tone::Info, "This looks like it has a password in it. That part is left out of the file.")
            } else {
                (
                    Tone::Warning,
                    "This looks like it has a password in it. Whoever sees the sheet can read it.",
                )
            };
            el.child(
                div().debug_selector(|| "export-help-secret".into()).w_full().child(remark(tone, words, cx)),
            )
        });
        Some(field("If something goes wrong", own, cx).into_any_element())
    }

    /// The switch for the logo, where there is one. What was chosen is remembered.
    fn logo_option(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.choices.takes_logo(&self.design) {
            return None;
        }
        if self.choices.hides_names() {
            let words = "Names are off, so the logo and the organisation are left out too.";
            return Some(quiet(words, cx).into_any_element());
        }
        let choose = Self::pick(cx, |c, v| c.logo = v);
        let choose = move |on, window: &mut Window, cx: &mut App| {
            crate::logo::set_on_exports(on, cx);
            choose(on, window, cx);
        };
        let switch = toggle("logo", "Logo", self.choices.logo, cx, choose);
        if self.choices.kind != Kind::Package {
            return Some(switch.into_any_element());
        }
        let words = match self.choices.logo && !self.choices.labels {
            true => {
                "Names are off, so the drawings have no logo. The documents and the project file in the package keep it."
            }
            false => "The project file in the package keeps its logo.",
        };
        Some(div().flex().flex_col().gap_1().child(switch).child(quiet(words, cx)).into_any_element())
    }

    /// Whether gear that is only in a rack is drawn, where the diagram has some.
    fn rack_gear(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = rack_only(&self.design).count();
        (count > 0).then(|| {
            let name = format!("Draw {} ({count})", rack_gear_name(&self.design));
            let choose = Self::pick(cx, |c, v| c.rack_gear = v);
            toggle("rack-gear", name, self.choices.rack_gear, cx, choose).into_any_element()
        })
    }

    /// Which columns are in a list. A wide one goes on beyond what the preview has room for.
    fn column_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let groups = self.choices.kind.columns();
        let headings = match self.view() {
            Some(View::Table { headings, .. }) => headings.as_slice(),
            _ => &[],
        };
        // Prices are only a column where there are some.
        let priced = self.choices.kind != Kind::PartsList
            || self.design.devices.iter().any(|d| d.price_usd.is_some_and(|p| p > 0.));
        if groups.is_empty() && headings.is_empty() {
            return;
        }
        let switches = groups.iter().filter(|_| priced).map(|(group, name)| {
            let group = *group;
            let on = !self.choices.no_columns.contains(&group);
            let choose = Self::pick(cx, move |c, on: bool| {
                c.no_columns.retain(|g| *g != group);
                if !on {
                    c.no_columns.push(group);
                }
            });
            let choose = move |on, window: &mut Window, cx: &mut App| {
                super::addresses::keep_columns(group, on, cx);
                choose(on, window, cx);
            };
            toggle(format!("columns-{group:?}"), *name, on, cx, choose)
        });
        let all = headings.iter().map(|h| h.replace('_', " ")).collect::<Vec<_>>().join(", ");
        let own = div()
            .debug_selector(|| "export-columns".into())
            .flex()
            .flex_col()
            .gap_1p5()
            .children(switches)
            .when(!all.is_empty(), |el| {
                el.child(quiet(format!("{} columns in the file: {all}.", headings.len()), cx))
            })
            // Two columns say where something is, and only one of them holds.
            .when(self.choices.kind == Kind::Inventory, |el| {
                let words = "Where a device stands is in the column place. The column location has the words that somebody typed, which can be older.";
                el.child(quiet(words, cx))
                    .child(quiet("Names and addresses are always in this list. A safe copy has others in their place.", cx))
            });
        out.push(field("Columns", own, cx).into_any_element());
    }

    /// Whether things on hidden layers are drawn, where there are some.
    fn hidden_things(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.choices.on_hidden_layers(&self.design);
        (count > 0).then(|| {
            let on = self.choices.hidden;
            let choose = Self::pick(cx, |c, v| c.hidden = v);
            let switch = toggle("hidden-things", "Things on hidden layers", on, cx, choose);
            let things = if count == 1 {
                "1 thing on a hidden layer is"
            } else {
                &format!("{count} things on hidden layers are")
            };
            let words = match (on, self.has_lists()) {
                (true, _) => format!("{things} drawn too."),
                (false, false) => format!("{things} left out."),
                (false, true) => {
                    format!("{things} left out of the drawing. The lists have all devices and links.")
                }
            };
            div().flex().flex_col().gap_1().child(switch).child(quiet(words, cx)).into_any_element()
        })
    }

    /// The Sheet and Lifelines go by what there is, and not by which layers are in view. Whoever has
    /// hidden something from others has to know.
    fn hidden_gear(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_copy = self.choices.kind == Kind::SafeCopy;
        let count = match self.choices.kind {
            Kind::SafeCopy => self.choices.hidden_in_copy(&self.design),
            Kind::Sheet => self.hidden_gear[0],
            Kind::Plan => self.hidden_gear[1],
            _ => 0,
        };
        let words = match count {
            0 => return None,
            1 if is_copy => "1 device or zone on a hidden layer is in it too.".to_owned(),
            n if is_copy => format!("{n} devices and zones on hidden layers are in it too."),
            1 => "1 device on a hidden layer is in it too.".to_owned(),
            n => format!("{n} devices on hidden layers are in it too."),
        };
        let own = div().debug_selector(|| "export-hidden-gear".into()).child(quiet(words, cx));
        Some(field("Hidden layers", own, cx).into_any_element())
    }

    fn render_reach(&self, cx: &Context<Self>) -> AnyElement {
        let kind = self.choices.kind;
        let racks_only = kind.reach() == Cut::Racks;
        // These two list what stands outside the racks as well.
        let only_racks = racks_only && !matches!(kind, Kind::PartsList | Kind::InstallPacket);
        let all = if only_racks || kind == Kind::Labels { "All racks" } else { "The whole design" };
        let mut picks: Vec<(Reach, SharedString)> = vec![(Reach::All, all.into())];
        if !racks_only && self.selected > 0 {
            picks.push((Reach::Selection, format!("What is selected ({})", self.selected).into()));
        }
        let area = |(id, name): &(Option<Id>, SharedString)| (Reach::Area(id.clone()), name.clone());
        let place = |(id, name): &(Id, SharedString)| (Reach::Area(Some(id.clone())), name.clone());
        let now = self.choices.covers();
        if racks_only || kind == Kind::Labels {
            picks.extend(self.areas.iter().map(area));
            // One without racks stays chosen from another kind, and the preview says that it has none.
            if !picks.iter().any(|p| p.0 == now) {
                picks.extend(self.places.iter().map(place).filter(|p| p.0 == now));
            }
        } else {
            picks.extend(self.places.iter().map(place));
            let loose =
                self.areas.iter().filter(|(id, _)| !self.places.iter().any(|p| Some(&p.0) == id.as_ref()));
            picks.extend(loose.map(area));
        }
        picks.extend(self.racks.iter().map(|(id, name)| (Reach::Rack(id.clone()), rack_named(name))));
        let choose = Self::pick(cx, |c, v| {
            (c.reach, c.reach_as_open) = (v, false);
            c.label.page = 0;
        });
        field("Include", menu("reach", "Include", &now, picks, choose), cx).into_any_element()
    }

    fn diagram_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let c = &self.choices;
        let styles = [(Drawn::Flat, "Flat"), (Drawn::Iso, "3D"), (Drawn::Blueprint, "Blueprint")];
        let choose = Self::pick(cx, |c, v| c.projection = v);
        out.push(
            field("Style", segments("style", "Style", &styles, c.projection, cx, choose), cx)
                .into_any_element(),
        );
        if c.projection == Drawn::Blueprint {
            if c.kind == Kind::Diagram {
                out.push(quiet("A blueprint has its own paper and a title block.", cx).into_any_element());
            }
        } else if matches!(c.kind, Kind::Diagram | Kind::Viewer) {
            let mut grounds = vec![(Ground::White, "White"), (Ground::Dark, "Dark")];
            if c.kind == Kind::Diagram && c.picture != Picture::Jpg {
                grounds.push((Ground::Clear, "None"));
            }
            let choose = Self::pick(cx, |c, v| c.ground = v);
            out.push(
                field("Background", segments("ground", "Background", &grounds, c.ground, cx, choose), cx)
                    .into_any_element(),
            );
        }
        let mut colours: Vec<(Option<ColourBy>, SharedString)> = vec![(None, "Nothing".into())];
        colours.extend(ColourBy::ALL.iter().map(|by| (Some(*by), by.label().into())));
        let choose = Self::pick(cx, |c, v| c.colour_by = v);
        out.push(
            field("Colour by", menu("colour", "Colour by", &c.colour_by, colours, choose), cx)
                .into_any_element(),
        );
        out.push(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(eyebrow("Show", cx))
                .child(toggle("names", "Names and labels", c.labels, cx, Self::pick(cx, Choices::show_names)))
                .children(as_last_words("names-as-last", self.bare_as_last.0, cx))
                .children(self.click_option(cx))
                .when(!c.labels, |el| el.children(self.written_stays().map(|words| quiet(words, cx))))
                .children(self.address_option(cx))
                .child(toggle("risks", "Weak points", c.risks, cx, Self::pick(cx, |c, v| c.risks = v)))
                .into_any_element(),
        );
    }

    /// Whether these switches are about the drawing alone, as lists beside it have everything.
    fn has_lists(&self) -> bool {
        matches!(self.choices.kind, Kind::Documentation | Kind::Package)
    }

    /// Says so, below the switches.
    fn lists_have_all(&self) -> &'static str {
        match self.choices.kind {
            Kind::Package => {
                "These are about the drawings. The lists and the project file have names, addresses and all gear either way. The Sheet, the racks and the services are drawn with all gear."
            }
            _ => {
                "These are about the drawing. The lists have names, addresses and all gear either way, and the Sheet has all gear."
            }
        }
    }

    /// For a clean picture that still says what is what to whoever clicks.
    fn click_option(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.choices.kind != Kind::Viewer || self.choices.labels {
            return None;
        }
        let on = self.choices.names_on_click;
        let choose = Self::pick(cx, |c, v| c.names_on_click = v);
        let words = match on {
            true => "This file holds the names: in the title, the details, the sheet and the search.",
            false => "No name is in the file. A click says \u{201c}Switch 3\u{201d}.",
        };
        let switch = toggle("names-on-click", "Names when clicked", on, cx, choose);
        Some(div().flex().flex_col().gap_1p5().child(switch).child(quiet(words, cx)).into_any_element())
    }

    /// What somebody wrote or put on the drawing stays without names, so that is said.
    fn written_stays(&self) -> Option<String> {
        let (texts, pictures) = on_drawing(&self.design, &self.choices);
        let one = texts + pictures == 1;
        let texts = (texts > 0).then(|| count(texts, "text", "texts"));
        let pictures = (pictures > 0).then(|| count(pictures, "picture", "pictures"));
        let all = [texts, pictures].into_iter().flatten().collect::<Vec<_>>();
        (!all.is_empty())
            .then(|| format!("{} on the drawing {}.", all.join(" and "), if one { "stays" } else { "stay" }))
    }

    /// The switch for addresses, where a device has one. What was chosen is remembered, but not
    /// what was without names.
    fn address_option(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let filled = |text: &Option<String>| text.as_ref().is_some_and(|t| !t.trim().is_empty());
        let page = self.choices.kind == Kind::Viewer;
        let has = |d: &nexmap_model::Device| {
            !d.is_parked() && filled(&d.management_ip) || page && d.interfaces.iter().any(|p| filled(&p.ip))
        };
        let inside = page
            && (!self.design.subnets.is_empty() || self.design.services.iter().any(|s| filled(&s.address)));
        if !inside && !self.design.devices.iter().any(has) {
            return None;
        }
        let name = if self.has_lists() { "Addresses on the drawing" } else { "Addresses" };
        if !self.choices.labels && !page {
            // They stand under the names, so without those there is no place for them.
            return Some(resting("addresses", name, cx).into_any_element());
        }
        let names = self.choices.labels;
        let choose = Self::pick(cx, |c, v| {
            *(if c.labels { &mut c.addresses } else { &mut c.bare_addresses }) = v;
        });
        let choose = move |on, window: &mut Window, cx: &mut App| {
            if names {
                super::addresses::keep(on, cx);
            }
            choose(on, window, cx);
        };
        let on = self.choices.has_addresses();
        let switch = toggle("addresses", name, on, cx, choose);
        if !page {
            return Some(switch.into_any_element());
        }
        let words = match on {
            true if names => "They are in the details and the search too.",
            true => "They are in the details and the search, in this file only.",
            false => {
                "No address is in the file, not in the details or in texts either. One in an unusual spelling or in a picture stays, and so does a name such as nas.example."
            }
        };
        Some(div().flex().flex_col().gap_1p5().child(switch).child(quiet(words, cx)).into_any_element())
    }

    fn plan_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let c = &self.choices;
        let ways = [(Arranged::ByMachine, "By machine"), (Arranged::ByNeed, "By need")];
        let choose = Self::pick(cx, |c, v| c.arranged = v);
        out.push(
            field("Arranged", segments("arranged", "Arranged", &ways, c.arranged, cx, choose), cx)
                .into_any_element(),
        );
        if c.rack_picture != RackPicture::Pdf {
            let grounds = [(Ground::White, "White"), (Ground::Dark, "Dark"), (Ground::Clear, "None")];
            let choose = Self::pick(cx, |c, v| c.ground = v);
            out.push(
                field("Background", segments("ground", "Background", &grounds, c.ground, cx, choose), cx)
                    .into_any_element(),
            );
        }
        out.push(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(eyebrow("Show", cx))
                .child(toggle("names", "Names", c.labels, cx, Self::pick(cx, |c, v| c.labels = v)))
                .children(as_last_words("names-as-last", self.bare_as_last.0, cx))
                .when(!c.labels, |el| {
                    el.child(quiet(
                        "Each thing says only what kind it is. Addresses, ports, places and your own pictures are left out.",
                        cx,
                    ))
                })
                .into_any_element(),
        );
    }

    /// Which floor, and what is on it.
    fn one_floor_options(&self, out: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let c = &self.choices;
        let top = out.len();
        let paper = c.rack_picture == RackPicture::Pdf;
        let floors = plans::in_order(&self.design);
        if floors.len() > 1 {
            let mut picks: Vec<(Option<Id>, SharedString)> = Vec::new();
            if paper {
                picks.push((None, format!("All {} floors", floors.len()).into()));
            }
            picks.extend(
                floors.iter().map(|p| (Some(p.id.clone()), plans::told_apart(&self.design, p).into())),
            );
            // A picture has one, so it is the first when none was chosen.
            let now =
                if paper { c.floor.clone() } else { floors::inside(&self.design, &c.floors(), false).pop() };
            let choose = Self::pick(cx, |c, v| c.floor = v);
            let options = c.floors_of(&self.design);
            let left = floors::left_out(&self.design, &options, paper);
            let empty = floors::say_skipped(&self.design, &options).filter(|_| paper);
            let own = div()
                .flex()
                .flex_col()
                .items_start()
                .gap_1p5()
                .child(menu("floor", "Floor", &now, picks, choose))
                .when_some(empty, |el, words| {
                    el.child(div().debug_selector(|| "floors-empty".into()).child(quiet(words, cx)))
                })
                .when_some(floors::say_left_out(&left), |el, words| {
                    let all = Self::pick(cx, |c, ()| (c.floor, c.rack_picture) = (None, RackPicture::Pdf));
                    el.child(div().debug_selector(|| "floors-left-out".into()).child(quiet(words, cx))).child(
                        Button::new("export-all-floors")
                            .debug_selector(|| "export-all-floors".into())
                            .outline()
                            .small()
                            .label(if paper { "Take all floors" } else { "Take all floors as a PDF" })
                            .on_click(move |_, window, cx| all((), window, cx)),
                    )
                });
            out.push(field("Floor", own, cx).into_any_element());
        }
        let waiting = nexmap_ground::placing::not_placed(&self.design, None, None);
        let waiting = waiting.iter().filter(|w| !w.nowhere && self.is_wanted(&w.what)).count();
        if waiting > 0 {
            let words = match waiting {
                1 => "One thing has no place on a floor yet, so it is not in it.".to_owned(),
                n => format!("{n} things have no place on a floor yet, so they are not in it."),
            };
            out.push(quiet(words, cx).into_any_element());
        }
        let on = floors::inside(&self.design, &c.floors(), paper);
        let here: Vec<&Spot> = self.design.spots.iter().filter(|s| on.contains(&s.floor_plan_id)).collect();
        let racks = here.iter().filter(|s| s.what.kind == SpotKind::Rack).count();
        let stands: HashSet<&Id> =
            here.iter().filter(|s| s.what.kind == SpotKind::Device).map(|s| &s.what.id).collect();
        let without = |rack: bool| {
            let own = here.iter().filter(|s| (s.what.kind == SpotKind::Rack) == rack);
            own.filter(|s| !self.is_wanted(&s.what)).count()
        };
        let gone = (without(false), without(true));
        let (which, menu) = self.only_option(&stands, racks, cx);
        out.extend(menu);
        if self.floors_as_last && gone != (0, 0) {
            out.insert(top, self.as_last_time(&which, gone, cx));
        }
        let choose = Self::pick(cx, |c, v| c.floor_racks = v);
        let name = format!("Racks ({racks})");
        let switch =
            (racks > 0).then(|| toggle("floor-racks", name, c.floor_racks, cx, choose).into_any_element());
        let kinds = self.kinds_option(|d| stands.contains(&d.id), switch, cx);
        let pictures = self.design.floor_plans.iter().any(|p| p.picture.is_some());
        let shown = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(eyebrow("Show", cx))
            .children(kinds)
            .child(toggle("names", "Names", c.labels, cx, Self::pick(cx, |c, v| c.labels = v)))
            .children(as_last_words("names-as-last", self.bare_as_last.0, cx))
            .when(!c.labels, |el| {
                el.child(quiet(
                    "Each thing says only what kind it is. Rooms and floors have no names either.",
                    cx,
                ))
            })
            .when(pictures, |el| {
                let choose = Self::pick(cx, |c, v| c.floor_picture = v);
                el.child(toggle("floor-picture", "The plan under it", c.floor_picture, cx, choose))
            })
            .when(pictures && c.floor_picture, |el| {
                if c.labels {
                    el.child(quiet("Only the part that a floor shows is in the file.", cx))
                } else {
                    let words =
                        "What is written on the plan can still be read, such as a name or an address.";
                    el.child(remark(Tone::Warning, words, cx))
                }
            })
            .when(pictures && c.floor_picture && gone != (0, 0), |el| {
                let words = quiet("What is drawn in the plan itself stays.", cx);
                el.child(div().debug_selector(|| "drawn-stays".into()).child(words))
            });
        out.push(shown.into_any_element());
        if self.unscaled(paper) {
            let words = "A floor without a scale says \u{201c}Not to scale\u{201d} where the others have a scale bar.";
            out.push(quiet(words, cx).into_any_element());
        }
    }

    /// How large a floor is on its paper: whatever fills it, or a round scale at which people can
    /// measure with a ruler. Only those are offered that fit.
    fn ratio_option(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let c = &self.choices;
        let options = c.floors_of(&self.design);
        let all = floors::ratios(&self.design, &options);
        if all.is_empty() && c.floor_ratio.is_none() {
            return;
        }
        let mut picks: Vec<(Option<u32>, SharedString)> = vec![(None, "As large as it fits".into())];
        for (n, ratio) in all.iter().enumerate() {
            let words = floors::say_ratio(*ratio, c.unit);
            let words = if n == 0 { format!("{words}, the largest that fits") } else { words };
            picks.push((Some(*ratio), words.into()));
        }
        if let Some(gone) = c.floor_ratio.filter(|r| !all.contains(r)) {
            let words = floors::say_ratio(gone, c.unit);
            let fits = floors::has_room(&self.design, &options, gone);
            let words = if fits { words } else { format!("{words}, too large for this paper") };
            picks.push((Some(gone), words.into()));
        }
        let choose = Self::pick(cx, |c, v| c.floor_ratio = v);
        let own = div()
            .debug_selector(|| "floor-ratio".into())
            .flex()
            .flex_col()
            .gap_1p5()
            .child(menu("floor-ratio", "Scale", &c.floor_ratio, picks, choose))
            .when(c.floor_ratio.is_some(), |el| {
                let words = match self.may_be_photo() {
                    true => "Print it at 100 %, not fitted to the page. On a photo taken at a slant, a ruler is off.",
                    false => "Print it at 100 %, not fitted to the page, and a ruler is right on it.",
                };
                el.child(quiet(words, cx))
            });
        out.push(field("Scale", own, cx).into_any_element());
    }

    /// Whether a floor shows this thing, as far as its kind goes.
    fn is_wanted(&self, what: &SpotThing) -> bool {
        match what.kind {
            SpotKind::Rack => self.choices.floor_racks,
            _ => self
                .design
                .devices
                .get(what.id.as_str())
                .is_none_or(|d| !self.choices.floor_leave_out.contains(kinds::kind_of(d))),
        }
    }

    /// Says that a choice of the last time still holds, before a floor goes to somebody who needs all
    /// of it, with one click for that.
    fn as_last_time(&self, which: &str, gone: (usize, usize), cx: &Context<Self>) -> AnyElement {
        let all = Self::pick(cx, |c, ()| {
            c.floor_leave_out.clear();
            c.floor_racks = true;
        });
        div()
            .debug_selector(|| "floor-as-last".into())
            .flex()
            .flex_col()
            .items_start()
            .gap_1p5()
            .child(remark(Tone::Info, last_time_words(which, gone, &self.choices), cx).w_full())
            .child(
                Button::new("floor-everything")
                    .debug_selector(|| "floor-everything".into())
                    .outline()
                    .small()
                    .label("Show everything")
                    .on_click(move |_, window, cx| all((), window, cx)),
            )
            .into_any_element()
    }

    /// One click for a floor with only some of its things, such as the cameras for an electrician.
    /// Beside it what is chosen now, in words.
    fn only_option(
        &self,
        stands: &HashSet<&Id>,
        racks: usize,
        cx: &Context<Self>,
    ) -> (SharedString, Option<AnyElement>) {
        let own: SharedString = "Not everything".into();
        let c = &self.choices;
        let has_racks = racks > 0;
        let here = kinds::among(self.design.devices.iter().filter(|d| stands.contains(&d.id)));
        if here.len() + usize::from(has_racks) < 2 {
            return (own, None);
        }
        // What is kept: kinds of devices, and whether racks are.
        type Kept = (Kinds, bool);
        let all: Kept = (here.iter().map(|(kind, _)| kind.clone()).collect(), has_racks);
        let mut picks: Vec<(Kept, SharedString)> = vec![(all.clone(), "Everything".into())];
        let point = DeviceType::AccessPoint.label();
        let both: Kinds = [point, kinds::cameras()].map(String::from).into();
        if both.is_subset(&all.0) {
            picks.push(((both, false), "Only access points and cameras".into()));
        }
        if all.0.contains(kinds::cameras()) {
            let mut rest = all.0.clone();
            rest.remove(kinds::cameras());
            picks.insert(1, ((rest, has_racks), "Without cameras".into()));
        }
        let one = |(kind, n): &(String, usize)| {
            let name = match kind.as_str() {
                kind if kind == point => "access points",
                kind if kind == kinds::cameras() => "cameras",
                kind => kind,
            };
            ((Kinds::from([kind.clone()]), false), SharedString::from(format!("Only {name} ({n})")))
        };
        picks.extend(here.iter().map(one));
        if has_racks {
            picks.push(((Kinds::new(), true), format!("Only racks ({racks})").into()));
        }
        // The first of two that come to the same.
        let mut seen: Vec<Kept> = Vec::new();
        picks.retain(|(kept, _)| {
            let new = !seen.contains(kept);
            seen.push(kept.clone());
            new
        });
        let now: Kept = (all.0.difference(&c.floor_leave_out).cloned().collect(), has_racks && c.floor_racks);
        let which = picks.iter().find(|p| p.0 == now).map_or(own, |p| p.1.clone());
        if !seen.contains(&now) {
            picks.push((now.clone(), "Own choice".into()));
        }
        // Another floor may have kinds that this one has not, and they are left out as well where
        // only some are wanted.
        let known = kinds::among(self.design.devices.iter());
        let choose = Self::pick(cx, move |c, (kept, racks): Kept| {
            let whole = racks == has_racks && all.0.iter().all(|k| k == kinds::cameras() || kept.contains(k));
            for (kind, _) in &known {
                if kept.contains(kind) || (whole && !all.0.contains(kind)) {
                    c.floor_leave_out.remove(kind);
                } else {
                    c.floor_leave_out.insert(kind.clone());
                }
            }
            c.floor_racks = racks || whole;
        });
        let own = menu("floor-only", "What is on it", &now, picks, choose);
        let own = div().debug_selector(|| "floor-only".into()).child(own);
        (which, Some(field("What is on it", own, cx).into_any_element()))
    }

    /// Whether one of the floors that are taken has no scale.
    fn unscaled(&self, paper: bool) -> bool {
        let inside = floors::inside(&self.design, &self.choices.floors(), paper);
        let plans = inside.iter().filter_map(|id| self.design.floor_plans.get(id.as_str()));
        plans.into_iter().any(|p| p.metres_per_unit.is_none_or(|m| m <= 0.))
    }

    /// Whether a photo may lie under one of the floors that are taken.
    fn may_be_photo(&self) -> bool {
        let options = self.choices.floors_of(&self.design);
        let inside = floors::inside(&self.design, &options, true);
        options.picture && options.photos.iter().any(|id| inside.contains(id))
    }

    /// What floor plans give away, of the kinds that go along.
    pub fn floors_show(&self) -> String {
        let goes = |kind: nexmap_model::DeviceType| {
            let mut all = self.design.devices.iter().filter(|d| d.device_type == kind);
            all.any(|d| !self.choices.leave_out.contains(kinds::kind_of(d)))
        };
        let cameras = goes(nexmap_model::DeviceType::Camera);
        let doors = goes(nexmap_model::DeviceType::DoorController);
        let too = match (cameras, doors) {
            (true, true) => " That shows where cameras and doors are, too.",
            (true, false) => " That shows where cameras are, too.",
            (false, true) => " That shows where doors are watched, too.",
            (false, false) => "",
        };
        let what = floors_have(&self.design);
        // They show where cameras are, so each copy is asked again, and nobody misses them unsaid.
        let off = match self.before.had_floors && !self.choices.keep_floors {
            true => " The last copy had them. This one only has them if you turn this on.",
            false => "",
        };
        format!("{what}{too}{off}")
    }

    /// What this copy goes without because copies before it did.
    fn as_before(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let c = &self.choices;
        let here = kinds::among(self.design.devices.iter()).into_iter().map(|(kind, _)| kind);
        let still = here.filter(|k| self.before.kinds.contains(k) && c.leave_out.contains(k));
        let name = |k: String| if k == kinds::cameras() { "Cameras".to_owned() } else { k };
        let makers = (self.before.makers && !c.keep_hardware).then(|| "makers and models".to_owned());
        let all: Vec<String> = still.map(name).chain(makers).collect();
        (!all.is_empty()).then(|| {
            let words = format!("Left out as before: {}.", all.join(", "));
            div()
                .debug_selector(|| "copy-as-before".into())
                .child(remark(Tone::Info, words, cx))
                .into_any_element()
        })
    }

    /// Where things stand is left out of a safe copy unless somebody says otherwise.
    fn floor_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let c = &self.choices;
        if self.design.floor_plans.is_empty() {
            return;
        }
        let pictures = self.design.floor_plans.iter().any(|p| p.picture.is_some());
        let own = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(toggle(
                "keep-floors",
                "Floor plans",
                c.keep_floors,
                cx,
                Self::pick(cx, |c, v| c.keep_floors = v),
            ))
            .child(quiet(self.floors_show(), cx))
            .when(c.keep_floors && pictures, |el| {
                let choose = Self::pick(cx, |c, v| c.keep_floor_pictures = v);
                el.child(div().pl_3().flex().flex_col().gap_1p5()
                    .child(toggle("keep-floor-pictures", "Their pictures too", c.keep_floor_pictures, cx, choose))
                    .when(c.keep_floor_pictures, |el| el.child(remark(
                        Tone::Warning,
                        "What you can see on a plan can be read, such as a name in its title. Look at the pictures beside this. What is covered, or outside the floor, is not in them.",
                        cx,
                    ))))
                    .when(c.keep_floor_pictures && !c.leave_out.is_empty(), |el| {
                        el.child(quiet("What is drawn on a plan itself stays, also a camera.", cx))
                    })
            });
        out.push(own.into_any_element());
    }

    /// What things cost and where they come from is for whoever does the job, unless they say so.
    fn buying_option(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (priced, stocked) = (self.design.priced(), self.design.stocked());
        if self.choices.kind != Kind::Package || priced + stocked == 0 {
            return None;
        }
        let on = self.choices.buying;
        let mut there = Vec::new();
        if priced > 0 {
            there.push(count(priced, "device with a price", "devices with a price"));
        }
        if stocked > 0 {
            there.push(count(stocked, "line with stock or a note", "lines with stock or a note"));
        }
        let there = there.join(" and ");
        let words = match on {
            true => format!("In the package: {there}. Whoever gets the project file sees them."),
            false => {
                let has_own = self.design.purchases.iter().any(|p| p.own == Some(true));
                let own = if has_own {
                    " Lines you added to the parts list stay, without their notes."
                } else {
                    ""
                };
                format!("Left out of the package: {there}.{own} Your project keeps everything.")
            }
        };
        let own = div()
            .debug_selector(|| "export-buying".into())
            .flex()
            .flex_col()
            .gap_1p5()
            .child(toggle(
                "keep-buying",
                "Prices, stock and buying notes",
                on,
                cx,
                Self::pick(cx, |c, v| c.buying = v),
            ))
            .child(quiet(words, cx))
            .when(!on && matches!(self.choices.sealed, Sealed::Protected(_)), |el| {
                let words = "The project file in the package has a password of its own. It goes along whole, with prices, stock and buying notes in it.";
                el.child(
                    div().debug_selector(|| "buying-goes-along".into()).child(remark(Tone::Warning, words, cx)),
                )
            });
        Some(field("Buying", own, cx).into_any_element())
    }

    /// What does not have to be ordered.
    fn there_option(&self, cx: &Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let choose = move |pick: Pick, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.count_as_there(pick, cx));
        };
        let own = div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1p5()
            .child(there::button(&self.choices.there, &self.versions, choose))
            .when(self.unread_version, |el| {
                let words = "This version could not be read, so nothing has changed.";
                el.child(remark(Tone::Warning, words, cx))
            })
            .when(self.choices.covers() != Reach::All, |el| {
                el.child(quiet(
                    "Stock, spares, lines of your own and what is left to order are only in the list of the whole design.",
                    cx,
                ))
            });
        own.into_any_element()
    }

    fn package_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let c = &self.choices;
        if !c.labels && package::has_sheet(&self.design) {
            let words = "Names are off, so the Sheet is left out: it is made of them.";
            out.push(quiet(words, cx).into_any_element());
        }
        out.push(
            toggle("configs", "Starter configs", c.configs, cx, Self::pick(cx, |c, v| c.configs = v))
                .into_any_element(),
        );
        out.extend(match &c.sealed {
            Sealed::Plain => (!self.says_along())
                .then(|| quiet("Anyone with the package can open everything in it.", cx).into_any_element()),
            Sealed::Protected(_) => remark(
                Tone::Warning,
                "Only the project file stays protected, as it was last saved. Anyone can read the pictures, lists and documents beside it.",
                cx,
            )
            .into_any_element()
            .into(),
            Sealed::Unread(why) => Some(remark(Tone::Bad, why.clone(), cx).into_any_element()),
        });
        if !matches!(c.sealed, Sealed::Protected(_)) && self.has_pages() {
            let words = "Of the page under a floor, only the part that is shown goes along. What is covered or hidden on the page can be brought back from the project file.";
            out.push(quiet(words, cx).into_any_element());
        }
    }

    pub(super) fn has_pages(&self) -> bool {
        self.design.floor_plans.iter().any(|p| p.picture.is_some())
    }

    fn config_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let Some(row) = self.config_shown() else { return };
        let picks = Syntax::ALL.iter().map(|s| (*s, s.label().into())).collect();
        let id = row.id.clone();
        let choose = Self::pick(cx, move |c, syntax| {
            c.syntaxes.insert(id.clone(), syntax);
        });
        out.push(
            field("Syntax", menu("syntax", "Syntax", &row.syntax, picks, choose), cx).into_any_element(),
        );
        if let Some(caution) = row.caution.clone() {
            out.push(remark(Tone::Warning, caution, cx).into_any_element());
        }
        if row.unsupported {
            out.push(
                quiet("Save all leaves this device out until you pick a syntax.", cx).into_any_element(),
            );
        }
        let theme = cx.theme();
        let todos =
            div().flex().flex_col().gap_2().child(eyebrow(format!("To do ({})", row.todos.len()), cx));
        out.push(
            if row.todos.is_empty() {
                todos.child(quiet("None. The design holds all this config needs.", cx))
            } else {
                todos.children(row.todos.iter().take(100).map(|(text, ports)| {
                    div()
                        .pl_2()
                        .border_l_2()
                        .border_color(Tone::Warning.colour(cx).opacity(0.6))
                        .text_xs()
                        .line_height(px(17.))
                        .text_color(theme.foreground)
                        .child(text.clone())
                        .when(!ports.is_empty(), |el| {
                            el.child(mono(ports.clone()).text_color(theme.muted_foreground))
                        })
                }))
            }
            .into_any_element(),
        );
    }

    pub(super) fn copy_config(&mut self, text: &str, name: &SharedString, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        cx.emit(ExportEvent::Copied(name.clone()));
    }

    pub(super) fn save_config(&mut self, row: &ConfigRow, cx: &mut Context<Self>) {
        let file = Export {
            file_name: row.file_name.clone(),
            media_type: "text/plain",
            bytes: row.text.as_bytes().to_vec(),
            notes: Vec::new(),
        };
        cx.emit(ExportEvent::Save { file: Arc::new(file), stay: true });
    }

    fn label_options(&self, out: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let l = &self.choices.label;
        let kinds = [
            (labels::Kind::Cables, "Cables"),
            (labels::Kind::Devices, "Devices"),
            (labels::Kind::Ports, "Ports"),
        ];
        let choose = Self::pick(cx, |c, v| {
            c.label.kind = v;
            c.label.page = 0;
        });
        out.push(
            field("Label", segments("label-kind", "What to label", &kinds, l.kind, cx, choose), cx)
                .into_any_element(),
        );
        let mut stocks: Vec<(StockPick, SharedString)> = labels::sheets()
            .iter()
            .enumerate()
            .map(|(i, s)| (StockPick::Sheet(i), format!("{}  ·  {}", s.name, s.note).into()))
            .collect();
        stocks.extend(labels::tapes().iter().enumerate().map(|(i, t)| (StockPick::Tape(i), t.name.into())));
        stocks.push((StockPick::Own, "My own sheet".into()));
        let choose = Self::pick(cx, |c, v| {
            c.label.stock = v;
            (c.label.start, c.label.page) = (1, 0);
        });
        out.push(field("Stock", menu("stock", "Stock", &l.stock, stocks, choose), cx).into_any_element());
        if l.stock == StockPick::Own {
            out.push(self.own_sheet(l, cx).into_any_element());
        }

        let styles = [(Style::Flat, "Flat"), (Style::Flag, "Flag")];
        let choose = Self::pick(cx, |c, v| c.label.style = v);
        let mut style = div().flex().flex_col().gap_2().child(eyebrow("How it goes on", cx)).child(segments(
            "label-style",
            "How it goes on",
            &styles,
            l.style,
            cx,
            choose,
        ));
        if l.style == Style::Flag {
            style = style
                .child(stepper(
                    "label-cable",
                    "Cable",
                    l.cable,
                    (2., 30., 0.5),
                    "mm",
                    cx,
                    Self::pick(cx, |c, v| c.label.cable = v),
                ))
                .child(quiet(
                    "Folds round the cable with the text on both faces. The strip in the middle stays blank.",
                    cx,
                ));
        }
        out.push(style.into_any_element());

        let fields: &[Printed] = match l.kind {
            labels::Kind::Cables => &[
                ("label-name", "Cable label", |f| &mut f.cable_label),
                ("label-near", "This end", |f| &mut f.near),
                ("label-far", "Far end", |f| &mut f.far),
                ("label-note", "Note of the port", |f| &mut f.note),
                ("label-colour", "Colour", |f| &mut f.colour),
                ("label-length", "Length", |f| &mut f.length),
                ("label-kind", "Kind and module", |f| &mut f.kind),
                ("label-unit", "Rack and unit", |f| &mut f.rack_unit),
            ],
            labels::Kind::Devices => &[
                ("label-model", "Make and model", |f| &mut f.model),
                ("label-tag", "Asset tag", |f| &mut f.asset_tag),
                ("label-unit", "Rack and unit", |f| &mut f.rack_unit),
            ],
            labels::Kind::Ports => &[
                ("label-panel", "Panel", |f| &mut f.panel),
                ("label-to", "Where it goes", |f| &mut f.goes_to),
                ("label-unused", "Unused ports", |f| &mut f.unused),
                ("label-unit", "Rack and unit", |f| &mut f.rack_unit),
            ],
        };
        let qr: Printed = ("label-qr", "QR code", |f| &mut f.qr);
        let mut now = l.fields;
        out.push(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(eyebrow("Print on it", cx))
                .children(fields.iter().chain([&qr]).map(|(id, name, of)| {
                    let of = *of;
                    let change = Self::pick(cx, move |c: &mut Choices, v| *of(&mut c.label.fields) = v);
                    toggle(*id, *name, *of(&mut now), cx, change)
                }))
                .when(self.design.logos().has_picture(), |el| {
                    let change = Self::pick(cx, |c, v| c.label.logo = v);
                    el.child(toggle("label-logo", "Logo", l.logo, cx, change))
                })
                .when(l.fields.qr, |el| {
                    el.child(quiet("The code holds the full path as plain text. It is not a web link.", cx))
                })
                .into_any_element(),
        );
        let mut print = div().flex().flex_col().gap_1p5().child(eyebrow("Printing", cx)).child(stepper(
            "label-copies",
            "Copies of each",
            l.copies as f64,
            (1., 20., 1.),
            "",
            cx,
            Self::pick(cx, |c, v: f64| c.label.copies = v as usize),
        ));
        if l.sheet().is_some() {
            print = print
                .child(stepper(
                    "label-right",
                    "Move right",
                    l.nudge.0,
                    (-10., 10., 0.5),
                    "mm",
                    cx,
                    Self::pick(cx, |c, v| c.label.nudge.0 = v),
                ))
                .child(stepper(
                    "label-down",
                    "Move down",
                    l.nudge.1,
                    (-10., 10., 0.5),
                    "mm",
                    cx,
                    Self::pick(cx, |c, v| c.label.nudge.1 = v),
                ))
                .child(quiet(
                    "Print at 100%, not “fit to page”. If the print lands slightly off, move it here.",
                    cx,
                ));
        }
        out.push(print.into_any_element());
    }

    fn own_sheet(&self, l: &LabelChoices, cx: &Context<Self>) -> Div {
        const NAMES: [&str; 6] = [
            "Label width",
            "Label height",
            "From the left edge",
            "From the top edge",
            "Gap across",
            "Gap down",
        ];
        let pages = [(SheetSize::A4, "A4"), (SheetSize::Letter, "Letter")];
        let problem = l.own.sheet().problem();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(segments(
                "own-page",
                "Page",
                &pages,
                l.own.page,
                cx,
                Self::pick(cx, |c, v| c.label.own.page = v),
            ))
            .child(stepper(
                "own-columns",
                "Across",
                l.own.columns as f64,
                (1., 20., 1.),
                "",
                cx,
                Self::pick(cx, |c, v: f64| c.label.own.columns = v as usize),
            ))
            .child(stepper(
                "own-rows",
                "Down",
                l.own.rows as f64,
                (1., 60., 1.),
                "",
                cx,
                Self::pick(cx, |c, v: f64| c.label.own.rows = v as usize),
            ))
            .children(self.own.iter().zip(NAMES).map(|(input, name)| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .text_sm()
                    .child(div().min_w_0().child(name))
                    .child(
                        div().w(px(84.)).flex_none().child(
                            Input::new(input)
                                .small()
                                .suffix(mono("mm").text_color(cx.theme().muted_foreground))
                                .aria_label(format!("{name}, in millimetres")),
                        ),
                    )
            }))
            .children(problem.map(|p| remark(Tone::Bad, p, cx)))
    }
}

/// Nobody without a rack knows what is only in one.
fn rack_gear_name(design: &Document) -> &'static str {
    if design.racks.is_empty() { "gear made for racks" } else { "gear that is only in a rack" }
}

/// What a floor has from the last time it went out. `gone` is how many devices and racks are left out.
fn last_time_words(which: &str, gone: (usize, usize), choices: &Choices) -> String {
    let gone = match gone {
        (n, 0) => count(n, "device is left out", "devices are left out"),
        (0, n) => count(n, "rack is left out", "racks are left out"),
        (a, b) => {
            format!("{} and {} are left out", count(a, "device", "devices"), count(b, "rack", "racks"))
        }
    };
    let ratio = choices.floor_ratio.map(|r| floors::say_ratio(r, choices.unit));
    let scale = ratio.map(|r| format!(" The scale is {r}.")).unwrap_or_default();
    format!("{which}, as last time. {gone}.{scale}")
}

/// What the floors of a safe copy show.
fn floors_have(design: &Document) -> &'static str {
    match (design.room_outlines.is_empty(), design.spots.is_empty()) {
        (false, false) => "The shape of the rooms, and where things stand.",
        (false, true) => "The shape of the rooms.",
        (true, false) => "Where things stand. No rooms are drawn.",
        (true, true) => "Only how large the floors are. No rooms are drawn, and nothing stands there.",
    }
}

/// Names that nobody has switched off in this window are off all the same, so that is said.
fn as_last_words(id: &'static str, is_as_last: bool, cx: &App) -> Option<impl IntoElement> {
    is_as_last.then(|| quiet("Off, as the last time.", cx).debug_selector(move || id.into()))
}

#[cfg(test)]
mod tests {
    use super::{Choices, Document, floors_have, last_time_words, rack_gear_name, rack_named};

    #[test]
    fn a_rack_is_called_one_once() {
        let names = ["Rack 1", "Core rack", "CR1", "Racket"].map(|n| rack_named(&n.into()).to_string());
        assert_eq!(names, ["Rack 1", "Core rack", "Rack CR1", "Rack Racket"]);
    }

    #[test]
    fn what_is_as_the_last_time_has_the_scale_too() {
        let said = |gone, floor_ratio| {
            last_time_words("No cameras", gone, &Choices { floor_ratio, ..Choices::default() })
        };
        assert_eq!(said((2, 0), None), "No cameras, as last time. 2 devices are left out.");
        assert_eq!(said((27, 1), None), "No cameras, as last time. 27 devices and 1 rack are left out.");
        assert_eq!(
            said((0, 1), Some(200)),
            "No cameras, as last time. 1 rack is left out. The scale is 1:200."
        );
    }

    #[test]
    fn a_project_without_racks_has_no_rack_only_gear() {
        let mut design = Document::new("Office");
        assert_eq!(rack_gear_name(&design), "gear made for racks");
        design.racks.insert(nexmap_model::Rack::new("R1", 42));
        assert_eq!(rack_gear_name(&design), "gear that is only in a rack");
    }

    #[test]
    fn floors_without_rooms_do_not_promise_them() {
        let mut design = nexmap_ground::samples::drawn();
        assert_eq!(floors_have(&design), "The shape of the rooms, and where things stand.");
        design.room_outlines.retain(|_| false);
        assert_eq!(floors_have(&design), "Where things stand. No rooms are drawn.");
        design.spots.retain(|_| false);
        assert!(floors_have(&design).starts_with("Only how large the floors are."));
    }
}

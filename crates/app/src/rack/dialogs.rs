//! Choosing a rack to add, pasting a parts list, and patching from the diagram.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, Textarea, TextareaState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::fit::{Between, Case, What};
use nexmap_model::{Document, Id};
use nexmap_rack::{
    Side,
    catalogue::RACK_KINDS,
    joining::{AS_IS, colour_by_kind, questions, remembered, settle_all, unsettled},
    parts_list::{self, Line, MountPlan, where_it_goes},
    patching::{PatchPlan, plan_patches},
    placement::Space,
    templates::{TEMPLATES, Template},
};

use super::{
    adding::AddForm,
    areas::AreaForm,
    bits::{key, tool},
    connect::PortDialog,
    floor::{Faces, Floor},
    many::ManyForm,
    paint,
    replace::ReplaceForm,
    room_list::{HomeForm, RoomList},
    rooms::{ChooseForm, DeleteForm, NameForm},
    stage::NOTICE,
    view::{RackDesigner, fit_out, is_bare_gear},
};
use crate::{
    audio::{self, Sound},
    motion::{MotionExt as _, dims},
    notes::{self, Whose},
    overlay,
    theme::{MONO, Signal},
    ui::{Tone, eyebrow, tab_leaves},
};

pub enum Dialog {
    /// Choosing racks to add.
    Templates(AddForm),
    PartsList(PartsList),
    Patch(PatchForm),
    Ports(PortDialog),
    Area(AreaForm),
    /// What becomes of the racks of a room that is deleted.
    Delete(DeleteForm),
    /// One room of many.
    Choose(ChooseForm),
    Name(NameForm),
    /// The building or the floor a room is in.
    Home(HomeForm),
    /// All rooms.
    Rooms(RoomList),
    /// Lengths or labels for many cables.
    Many(ManyForm),
    /// Other gear in the place of a device.
    Replace(ReplaceForm),
}

/// The cables that a plan would add, and what goes in between where that takes something.
pub struct PatchForm {
    pub plan: PatchPlan,
    pub cases: Vec<(Between, usize)>,
    /// An answer for each case, by its key.
    pub chosen: Vec<&'static str>,
}

pub struct PartsList {
    input: Entity<TextareaState>,
    lines: Vec<Line>,
    plan: MountPlan,
    /// Why the text could not be read.
    problem: Option<String>,
    _events: Subscription,
}

type Picture = (&'static Template, Rc<Floor>, Rc<RefCell<Faces>>);

thread_local! {
    /// Each template set up once, for its picture.
    static PICTURES: Rc<Vec<Picture>> = Rc::new(
        TEMPLATES
            .iter()
            .map(|template| {
                let mut document = Document::new("");
                template.add_to(&mut document);
                (template, Rc::new(Floor::new(&document)), Rc::default())
            })
            .collect(),
    );
}

/// The tallest template, in units. All pictures share its scale.
const TALLEST: f64 = 42.;

impl RackDesigner {
    pub(super) fn open_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        self.dialog = Some(dialog);
        self.dialog_focus.focus(window, cx);
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = matches!(self.dialog, Some(Dialog::Rooms(_)));
        if self.asking.is_some() {
            return self.drop_question(window, cx);
        }
        self.own_colour = false;
        if self.dialog.take().is_some() {
            audio::play(Sound::Close, cx);
            if self.listing && !list {
                return self.open_rooms(window, cx);
            }
            self.listing = false;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn open_parts_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rack.is_none() {
            return self.refuse("Add a rack first, then paste what goes into it.", cx);
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(9)
                .placeholder("2x 48-port switch\nPowerEdge R750\nUPS 3000VA\n2 x PDU 32A 230V")
        });
        let events = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.read_parts(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.keep_fields(cx);
        self.dialog = Some(Dialog::PartsList(PartsList {
            input,
            lines: Vec::new(),
            plan: MountPlan::default(),
            problem: None,
            _events: events,
        }));
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    /// Fills the open parts list. Used by tests and pictures.
    pub fn paste_parts(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::PartsList(list)) = &self.dialog {
            let input = list.input.clone();
            input.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
            self.read_parts(cx);
        }
    }

    fn read_parts(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::PartsList(list)) = &self.dialog else { return };
        let text = list.input.read(cx).value();
        let (lines, problem) = match parts_list::parse(&text) {
            Ok(lines) => (lines, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let plan = self
            .rack
            .as_ref()
            .and_then(|r| Space::in_document(self.document(), r.as_str()))
            .map(|space| parts_list::plan(&space, &lines))
            .unwrap_or_default();
        if let Some(Dialog::PartsList(list)) = &mut self.dialog {
            list.lines = lines;
            list.plan = plan;
            list.problem = problem;
        }
        cx.notify();
    }

    /// Mounts what the parts list plans.
    pub fn mount_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rack) = self.rack.clone() else { return };
        let Some(Dialog::PartsList(list)) = self.dialog.take() else { return };
        let mut ids = Vec::new();
        let mounted = self.edit("Mount parts list", cx, |d| {
            ids = parts_list::mount(d, rack.as_str(), &list.lines, &list.plan);
        });
        self.focus.focus(window, cx);
        if mounted {
            audio::play(Sound::Place, cx);
            self.edited(cx);
            let there = ids.iter().filter(|id| self.document().devices.contains(id.as_str())).count();
            self.session.update(cx, |s, cx| s.select(ids.into_iter().collect(), false, cx));
            self.say_done(list.plan.summary(there), cx);
        }
    }

    pub fn open_patch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Gear that was drawn has no ports yet. It gets those of its kind along with its cables.
        let mut document = self.document().clone();
        let ends: std::collections::HashSet<&Id> =
            self.document().links.iter().flat_map(|l| [&l.source_id, &l.target_id]).collect();
        let bare = self.floor.gear.iter().flatten().filter(|id| ends.contains(id));
        for device in bare.filter_map(|id| self.floor.device(id)).filter(|d| is_bare_gear(d)) {
            if let Some(outfit) = nexmap_rack::layouts::with_usual_ports(device) {
                document.devices.insert(outfit.clone());
                self.outfits.borrow_mut().insert(device.id.clone(), outfit);
            }
        }
        let plan = plan_patches(&document, self.unit);
        let pairs: Vec<_> = plan.patches.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
        let mut cases = questions(&document, &pairs, self.unit);
        // Another port would have to be found for each of them, so it is no answer for all.
        for (between, _) in &mut cases {
            between.ways.retain(|w| !matches!(w.what, What::Port { .. }));
        }
        let chosen = cases.iter().map(|(b, _)| b.ways.first().map_or(AS_IS, |w| w.key)).collect();
        self.open_dialog(Dialog::Patch(PatchForm { plan, cases, chosen }), window, cx);
    }

    /// Adds the cables the open plan lists.
    pub fn apply_patch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Patch(form)) = self.dialog.take() else { return };
        self.focus.focus(window, cx);
        let plan = form.plan;
        let answers: Vec<(Case, &'static str)> =
            form.cases.iter().map(|(b, _)| b.case).zip(form.chosen).collect();
        let (unit, colours) = (self.unit, self.new_colours(cx));
        let outfits = self.outfits.borrow().clone();
        let made = self.attempt("Patch from the diagram", cx, |d| {
            fit_out(d, &outfits, plan.patches.iter().flat_map(|p| [&p.a, &p.b]));
            let before: std::collections::HashSet<_> = d.rack_cables.ids().cloned().collect();
            let patched = plan.apply(d);
            let new: Vec<_> = d.rack_cables.ids().filter(|id| !before.contains(*id)).cloned().collect();
            for id in &new {
                let Some(between) = d.rack_cables.get(id.as_str()).and_then(|c| unsettled(d, c)) else {
                    continue;
                };
                let kept = remembered(d, between.case).map(str::to_owned);
                let key =
                    answers.iter().find(|(case, _)| *case == between.case).map(|(_, k)| (*k).to_owned());
                if let Some(key) = kept.or(key) {
                    settle_all(d, std::slice::from_ref(id), &key, unit)?;
                }
            }
            if let Some(colours) = &colours {
                // A converter brings a second cable, which is new too.
                let new: Vec<_> = d.rack_cables.ids().filter(|id| !before.contains(*id)).cloned().collect();
                colour_by_kind(d, &new, colours);
            }
            Ok::<_, nexmap_rack::cabling::ConnectError>(patched)
        });
        if let Some(patched) = made {
            audio::play(Sound::Connect, cx);
            self.say_done(plan.summary(patched), cx);
        }
    }

    /// The racks on offer, standing in a row at their true relative heights. `empty_first`
    /// is for when it is known where they go.
    fn render_offer(&self, tall: f32, hints: bool, empty_first: bool, cx: &mut Context<Self>) -> Div {
        let pictures = PICTURES.with(Rc::clone);
        let (sites, single): (Vec<&Picture>, Vec<&Picture>) =
            pictures.iter().partition(|(template, ..)| template.area.is_some());
        let empty = div().flex().flex_col().gap_2().child(eyebrow("Empty racks", cx)).child(
            div().flex().flex_wrap().items_center().gap_2().children(RACK_KINDS.iter().map(|kind| {
                Button::new(key("rack-kind", kind.key))
                    .debug_selector(|| format!("rack-kind-{}", kind.key))
                    .outline()
                    .xsmall()
                    .label(kind.label)
                    .tooltip(kind.hint)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_rack(kind, cx);
                        this.focus.focus(window, cx);
                    }))
            })),
        );
        let (before, after) = if empty_first { (Some(empty), None) } else { (None, Some(empty)) };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .children(before)
            .when(empty_first, |el| el.child(eyebrow("Ready-made racks", cx)))
            .child(
                div().flex().items_end().children(single.into_iter().map(|p| self.offer(p, tall, hints, cx))),
            )
            .child(eyebrow("Racks in several rooms", cx))
            .child(
                div()
                    .flex()
                    .items_end()
                    .children(sites.into_iter().map(|p| self.offer(p, (tall * 0.45).max(110.), hints, cx))),
            )
            .children(after)
    }

    /// One ready-made start: its picture, its name and what it is for.
    fn offer(
        &self,
        (template, floor, faces): &Picture,
        tall: f32,
        hints: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let (edge, muted, hover) = (theme.border, theme.muted_foreground, theme.muted);
        let spark = Signal::of(cx).spark;

        let (floor, faces, template) = (floor.clone(), faces.clone(), *template);
        div()
            .id(key("rack-template", template.key))
            .debug_selector(|| format!("rack-template-{}", template.key))
            .role(Role::Button)
            .aria_label(format!("{}. {}", template.label, template.hint))
            .tab_index(0)
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded(px(4.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .hover(|el| el.bg(hover))
            .focus_visible(|el| el.border_color(spark))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let faces = &mut faces.borrow_mut();
                        paint::miniature(&floor, faces, Side::Front, TALLEST, bounds, window, cx);
                    },
                )
                .w_full()
                .h(px(tall)),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(edge)
                    .h(px(if hints { 138. } else { 70. }))
                    .px_2()
                    .pt_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .overflow_hidden()
                    .child(eyebrow(template.tier.label(), cx))
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(template.label))
                    .when(hints, |el| {
                        el.child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(muted)
                                .child(template.hint),
                        )
                    }),
            )
            .when(!hints, |el| {
                el.tooltip(move |window, cx| {
                    component::tooltip::Tooltip::new(template.hint).build(window, cx)
                })
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.add_template(template, cx);
                this.focus.focus(window, cx);
            }))
    }

    /// What the screen shows before there is a rack.
    pub(super) fn render_empty(&mut self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let size = window.viewport_size();
        // Gear that is drawn wants a rack to go in, and not a rack that is full already.
        let drawn = nexmap_rack::placement::unplaced(self.document()).len();
        let about = match drawn {
            0 => "Pick one that is close to yours. You can change every part of it.".to_owned(),
            n => format!(
                "Your design has {} for a rack. Pick an empty one, and {} beside it, ready to go in.",
                if n == 1 { "1 device".into() } else { format!("{n} devices") },
                if n == 1 { "it waits" } else { "they wait" },
            ),
        };
        let tall =
            (f32::from(size.height) - if size.width >= px(1000.) { 420. } else { 380. }).clamp(170., 420.);
        div().id("rack-empty").size_full().overflow_y_scroll().flex().flex_col().items_center().child(
            div()
                .w_full()
                .max_w(px(1120.))
                .m_auto()
                .p_6()
                .flex()
                .flex_col()
                .gap_6()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(eyebrow("Rack designer", cx))
                        .child(
                            div()
                                .text_size(px(24.))
                                .line_height(px(30.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Plan a rack before you lift anything"),
                        )
                        .child(div().text_color(cx.theme().muted_foreground).child(about))
                        .child(
                            div().flex().items_center().gap_3().pt_2().child(
                                Button::new("rack-empty-room")
                                    .debug_selector(|| "rack-empty-room".into())
                                    .outline()
                                    .small()
                                    .icon(crate::assets::icon(Icon::Location))
                                    .label("Start with a room")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_room(None, window, cx);
                                    })),
                            ),
                        ),
                )
                .child(self.render_offer(tall, size.width >= px(1000.), drawn > 0, cx)),
        )
    }

    pub(super) fn render_dialog(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        // The window for ports says something after each cable. Its place is kept, so that the button
        // for the next one stays under the pointer.
        let keeps_place = matches!(self.dialog, Some(Dialog::Ports(_)));
        notes::on_screen(keeps_place || self.dialog.is_some() && self.notice.is_some(), cx);
        let size = window.viewport_size();
        let (title, about, width, body, action) = match self.dialog.as_ref()? {
            Dialog::Templates(form) => {
                let tall = (f32::from(size.height) - 760.).clamp(110., 240.);
                let offer = self.render_offer(tall, size.width >= px(1000.), true, cx);
                (
                    "Add a rack",
                    "Say where it goes, then choose one. You can change every part of it.".to_owned(),
                    1040.,
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(self.render_add_form(form, cx))
                        .child(offer)
                        .into_any_element(),
                    None,
                )
            }
            Dialog::PartsList(list) => {
                let rack = self.rack.as_ref().and_then(|r| self.document().racks.get(r.as_str()));
                let about = rack.map_or("Add a rack first.".to_owned(), |r| {
                    format!("One item to a line. It goes into {}, from the bottom up.", r.name)
                });
                let count = list.plan.placed();
                let action = Button::new("rack-mount-parts")
                    .primary()
                    .label(match count {
                        0 => "Mount".into(),
                        1 => "Mount 1 device".into(),
                        n => format!("Mount {n} devices"),
                    })
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, window, cx| this.mount_parts(window, cx)));
                (
                    "Paste a parts list",
                    about,
                    760.,
                    self.render_parts(list, cx).into_any_element(),
                    Some(action.into_any_element()),
                )
            }
            Dialog::Patch(form) => {
                let count = form.plan.patches.len();
                let cases = self.render_cases(&form.cases, &form.chosen, cx);
                let action = Button::new("rack-apply-patch")
                    .primary()
                    .label(match count {
                        0 => "Add cables".into(),
                        1 => "Add 1 cable".into(),
                        n => format!("Add {n} cables"),
                    })
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, window, cx| this.apply_patch(window, cx)));
                (
                    "Patch from the diagram",
                    "A cable for every link between racked devices, on the ports the link names.".to_owned(),
                    680.,
                    div()
                        .flex()
                        .flex_col()
                        .gap_5()
                        .children(cases)
                        .child(self.render_plan(&form.plan, cx))
                        .into_any_element(),
                    Some(action.into_any_element()),
                )
            }
            Dialog::Area(form) => (
                "New room",
                "Where racks stand: a room, a corner of one or a whole floor.".to_owned(),
                480.,
                self.render_area_form(form, cx).into_any_element(),
                Some(self.area_action(form, cx).into_any_element()),
            ),
            Dialog::Delete(form) => (
                "Delete room",
                self.delete_words(form),
                480.,
                self.render_delete(form, cx).into_any_element(),
                Some(self.delete_action(form, cx).into_any_element()),
            ),
            Dialog::Choose(form) => {
                let (title, about) = self.choose_words(form.why());
                (title, about, 480., self.render_choose(form, cx).into_any_element(), None)
            }
            Dialog::Name(form) => {
                let (title, about) = self.name_words(&form.what);
                let action = self.name_action(form, cx).into_any_element();
                (title, about, 400., self.render_name_form(form).into_any_element(), Some(action))
            }
            Dialog::Home(form) => (
                "Building or floor",
                self.home_words(form),
                480.,
                self.render_home_form(form, cx).into_any_element(),
                Some(self.home_action(form, cx).into_any_element()),
            ),
            Dialog::Rooms(list) => {
                let wide = 1040f32.min(f32::from(size.width) - 32.);
                (
                    "All rooms",
                    "Everything about your rooms in one place. Click one to go to it.".to_owned(),
                    1040.,
                    self.render_rooms(list, wide, cx).into_any_element(),
                    None,
                )
            }
            Dialog::Replace(form) => {
                let tall = (f32::from(size.height) - 440.).clamp(120., 320.);
                (
                    "Replace",
                    self.replace_words(form),
                    680.,
                    self.render_replace(form, tall, cx).into_any_element(),
                    Some(Self::replace_action(form, cx).into_any_element()),
                )
            }
            Dialog::Many(form) => {
                let (title, about) = Self::many_title(form);
                let tall = (f32::from(size.height) - 480.).clamp(140., 420.);
                (
                    title,
                    about,
                    840.,
                    self.render_many(form, tall, cx).into_any_element(),
                    Some(Self::many_action(form, cx).into_any_element()),
                )
            }
            Dialog::Ports(dialog) => {
                let tall = (f32::from(size.height) - 380.).clamp(120., 300.);
                (
                    "Connect ports",
                    "Pick a port on each side. The next pair is then ready to connect, as long as there is one.".to_owned(),
                    820.,
                    self.render_ports_dialog(dialog, tall, cx).into_any_element(),
                    Some(self.ports_actions(dialog, cx).into_any_element()),
                )
            }
        };
        // A question takes the place of what the window shows. There is never a second one.
        let asked = self.question_in_dialog(cx);
        let (title, about, body, action, asking) = match asked {
            Some((question, buttons)) => (
                "What goes in between?",
                "Then you are back at your ports.".to_owned(),
                question,
                Some(buttons),
                true,
            ),
            None => (title, about, body, action, false),
        };
        // This one stays open for the next cable, so there is nothing to cancel.
        let leave = if matches!(self.dialog, Some(Dialog::Ports(_))) { "Done" } else { "Cancel" };
        let space = overlay::space(window, cx);
        let theme = cx.theme();
        let card = div()
            .id("rack-dialog")
            .debug_selector(|| "rack-dialog".into())
            .role(Role::Dialog)
            .aria_label(title)
            .flex()
            .flex_col()
            .w(px(width).min(space.width - px(32.)))
            .max_h(space.height - px(32.))
            .rounded(px(6.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap_4()
                    .px_5()
                    .py_4()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_sm().text_color(theme.muted_foreground).child(about)),
                    )
                    .child(
                        tool("rack-dialog-close", Icon::Close, "Close", false)
                            .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                    ),
            )
            .child(div().id("rack-dialog-body").flex_1().min_h_0().overflow_y_scroll().p_5().child(body))
            .children(action.map(|action| {
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap_2()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .when(!asking, |el| {
                        el.child(
                            Button::new("rack-dialog-cancel")
                                .outline()
                                .label(leave)
                                .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                        )
                    })
                    .child(action)
            }))
            .opens("rack-dialog-arrives", 6.);
        Some(
            notes::window_ground(cx)
                .flex()
                .items_center()
                .justify_center()
                .child(dims("rack-dialog-dims", cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
                )
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_key_down(cx.listener(Self::dialog_key))
                        .child(card)
                        .focus_trap("rack-dialog-trap", &self.dialog_focus),
                )
                // What was just done, with its undo, would be hidden under the window.
                .child(
                    div()
                        .absolute()
                        .bottom(notes::place(Whose::Screen, cx))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .children(
                            self.render_notice(cx)
                                .or_else(|| keeps_place.then(|| div().h(NOTICE)))
                                .map(|el| el.relative().child(notes::measured(Whose::Screen))),
                        ),
                ),
        )
    }

    fn render_parts(&self, list: &PartsList, cx: &App) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // One line of the preview for each line of the list.
        let rows = list.lines.iter().enumerate().map(|(i, line)| {
            let mut units = list.plan.units.iter().filter(|u| u.line == i);
            let first = units.next();
            let more = units.clone().count();
            let missed = first.into_iter().chain(units).filter(|u| u.slot.is_none()).count();
            let (tone, place) = match first {
                None if line.gear.is_some() => (Tone::Neutral, "None".to_owned()),
                None => (Tone::Neutral, "Not recognised".to_owned()),
                Some(_) if missed > 0 && missed == more + 1 => (Tone::Bad, "No room".to_owned()),
                Some(unit) => {
                    let place = where_it_goes(unit.slot.as_ref());
                    let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
                    let gone = if missed > 0 { format!(", {missed} without room") } else { String::new() };
                    (
                        if missed > 0 || line.is_guess { Tone::Warning } else { Tone::Good },
                        format!("{place}{rest}{gone}"),
                    )
                }
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1p5()
                .border_b_1()
                .border_color(theme.table_row_border)
                .text_sm()
                .child(div().size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                .child(
                    div()
                        .w(px(34.))
                        .flex_none()
                        .font_family(MONO)
                        .text_xs()
                        .text_color(muted)
                        .child(format!("{}×", line.quantity)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(line.label.clone()))
                        .children(line.remark().map(|said| div().text_xs().text_color(muted).child(said))),
                )
                .child(div().flex_none().font_family(MONO).text_xs().text_color(muted).child(place))
        });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(tab_leaves(Textarea::new(&list.input).aria_label("Parts list")))
            .children(
                list.problem
                    .as_ref()
                    .map(|p| div().text_sm().text_color(Tone::Bad.colour(cx)).child(p.clone())),
            )
            .child(if list.lines.is_empty() {
                div()
                    .text_sm()
                    .text_color(muted)
                    .child("What it finds appears here before anything is mounted.")
            } else {
                div().flex().flex_col().child(eyebrow("Preview", cx)).children(rows)
            })
    }

    fn render_plan(&self, plan: &PatchPlan, cx: &App) -> Div {
        let unit = self.unit;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let line = || {
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1p5()
                .border_b_1()
                .border_color(theme.table_row_border)
                .text_sm()
        };
        let mut given: Vec<&Id> = Vec::new();
        for id in plan.patches.iter().flat_map(|p| [&p.a.device_id, &p.b.device_id]) {
            if self.floor.device(id).is_some_and(is_bare_gear) && !given.contains(&id) {
                given.push(id);
            }
        }
        let gets = given.iter().filter_map(|id| self.floor.device(id));
        let mut notes: Vec<String> =
            gets.map(|d| format!("{} gets the usual ports of its kind.", d.name)).collect();
        notes.extend(plan.conflicts.iter().take(50).map(ToString::to_string));
        notes.extend(plan.misfits.iter().take(50).map(|(_, why)| why.to_string()));
        notes.extend(plan.out_of_ports.iter().take(50).filter_map(|(id, count)| {
            let name = &self.floor.device(id)?.name;
            Some(format!("{name} has no free port for {count} more."))
        }));
        if plan.not_racked > 0 {
            notes.push(format!("Links to gear that is not in a rack: {}.", plan.not_racked));
        }
        if plan.already_patched > 0 {
            notes.push(format!("Links that already have their cable: {}.", plan.already_patched));
        }
        div()
            .flex()
            .flex_col()
            .gap_5()
            .when(!plan.patches.is_empty(), |el| {
                el.child(div().flex().flex_col().child(eyebrow("New cables", cx)).children(
                    plan.patches.iter().take(300).map(|patch| {
                        let [(a, pa), (b, pb)] = [&patch.a, &patch.b].map(|p| self.port_name(p));
                        line()
                            .child(
                                div()
                                    .w(px(54.))
                                    .flex_none()
                                    .font_family(MONO)
                                    .text_xs()
                                    .child(patch.label.clone()),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(format!("{a} {pa}")))
                            .child(div().flex_1().min_w_0().truncate().child(format!("{b} {pb}")))
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(MONO)
                                    .text_xs()
                                    .text_color(muted)
                                    .child(patch.length_ft.map_or("–".into(), |feet| unit.text(feet))),
                            )
                    }),
                ))
            })
            .when(plan.patches.is_empty(), |el| el.child(div().text_sm().child(plan.summary(0))))
            .when(!notes.is_empty(), |el| {
                el.child(div().flex().flex_col().child(eyebrow("Also", cx)).children(
                    notes.into_iter().map(|note| line().text_color(muted).child(div().min_w_0().child(note))),
                ))
            })
    }
}

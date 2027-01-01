//! The panels along the bottom: tables, checks and tools.

mod calculator;
mod checks;
mod compare;
mod path;
mod places;
mod rules;
mod tables;
mod text;

pub use rules::{already_here, declare as declare_rule};

use std::rc::Rc;

#[cfg(test)]
pub(crate) use checks::SCORE_EXPLAINED;
pub(crate) use compare::{copy_log, with_prices};
use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{Severity, topology::display_name};
use nexmap_model::{Document, Id};

use super::{
    analysis::Analysis,
    canvas::Canvas,
    fields::icon_button,
    library::art,
    picker::{Choice, Picker, PickerEvent},
    review::Ask,
    session::{Event, Session},
    spots::Spot,
};
use crate::{
    assets::icon,
    helps::{Helps, HelpsEvent},
    motion::{Mark, MarkLook},
    theme::MONO,
    watch::Watcher,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Inventory,
    Links,
    IpPlan,
    Vlans,
    Racks,
    Places,
    Checks,
    Health,
    Rules,
    Path,
    /// The design as NexText.
    Text,
    Compare,
}

impl Tab {
    pub(crate) const ALL: [Self; 12] = [
        Self::Inventory,
        Self::Links,
        Self::IpPlan,
        Self::Vlans,
        Self::Racks,
        Self::Places,
        Self::Checks,
        Self::Health,
        Self::Rules,
        Self::Path,
        Self::Text,
        Self::Compare,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Inventory => "Inventory",
            Self::Links => "Links",
            Self::IpPlan => "IP plan",
            Self::Vlans => "VLANs",
            Self::Racks => "Racks",
            Self::Places => "Places",
            Self::Checks => "Checks",
            Self::Health => "Health",
            Self::Rules => "Rules",
            Self::Path => "Path",
            Self::Text => "Text",
            Self::Compare => "Compare",
        }
    }
}

pub enum PanelEvent {
    Open,
    /// It takes at least this much height, if the window has it.
    Grow(Pixels),
    Close,
    ChooseVersion,
    FocusCanvas,
    /// Point out part of what was just selected, in the inspector.
    PointOut(Spot),
    /// Show a rack in the rack designer.
    OpenRack(Id),
    /// Show the gear in the racks that has no power.
    WithoutPower,
}

/// Which device a chooser is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    PathFrom,
    PathTo,
    PairFrom,
    PairTo,
}

pub struct Panel {
    session: Entity<Session>,
    canvas: Entity<Canvas>,
    analysis: Entity<Analysis>,
    /// The tasks that go with the design, once it is in a project.
    tasks: Option<Entity<Watcher>>,
    tab: Tab,
    shown: bool,
    pub(super) focus: FocusHandle,
    filter: Entity<InputState>,
    tables: tables::State,
    checks: checks::State,
    places: places::State,
    path: (Option<Id>, Option<Id>),
    pair: (Option<Id>, Option<Id>),
    /// The slot waiting for a device to be clicked on the canvas.
    asking: Option<Slot>,
    choosing: Option<(Slot, Entity<Picker>, Subscription)>,
    rules: rules::State,
    text: text::State,
    compare: compare::State,
    calculator: calculator::State,
    pub(crate) helps: Entity<Helps>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for Panel {}

impl Panel {
    pub fn new(
        session: Entity<Session>,
        canvas: Entity<Canvas>,
        analysis: Entity<Analysis>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
        let helps = cx.new(|cx| Helps::new(session.clone(), Default::default(), cx));
        let subscriptions = vec![
            cx.subscribe_in(&helps, window, |this, _, event, window, cx| {
                match event {
                    HelpsEvent::Show { shown, bring } => this.canvas.update(cx, |canvas, cx| {
                        canvas.propose(shown.clone(), *bring, cx);
                    }),
                    HelpsEvent::Closed if this.helps.focus_handle(cx).is_focused(window) => {
                        this.focus.focus(window, cx);
                    }
                    HelpsEvent::Closed => {}
                }
                cx.notify();
            }),
            cx.subscribe(&filter, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.tables.at = 0;
                    cx.notify();
                }
            }),
            cx.subscribe(&session, |this, _, event, cx| {
                if matches!(event, Event::Edited) {
                    this.design_changed(cx);
                }
                cx.notify();
            }),
            cx.observe(&analysis, |this, _, cx| {
                this.show_route(cx);
                cx.notify();
            }),
        ];
        Self {
            rules: rules::State::new(window, cx),
            text: text::State::new(window, cx),
            compare: compare::State::new(session.read(cx).document().clone()),
            calculator: calculator::State::new(window, cx),
            tables: tables::State::default(),
            checks: checks::State::default(),
            places: places::State::default(),
            helps,
            session,
            canvas,
            analysis,
            tasks: None,
            tab: Tab::Inventory,
            shown: false,
            focus: cx.focus_handle(),
            filter,
            path: (None, None),
            pair: (None, None),
            asking: None,
            choosing: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows which findings are in a task.
    pub fn follow_tasks(&mut self, tasks: Entity<Watcher>, cx: &mut Context<Self>) {
        self._subscriptions.push(cx.observe(&tasks, |_, _, cx| cx.notify()));
        self.helps.update(cx, |helps, cx| helps.follow_tasks(tasks.clone(), cx));
        self.tasks = Some(tasks);
        cx.notify();
    }

    pub fn open(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.shown = true;
        self.choosing = None;
        self.tables.at = 0;
        cx.emit(PanelEvent::Open);
        self.tab_shown(cx);
        cx.notify();
    }

    /// Shows the subnet calculator in place of the IP plan.
    pub fn open_calculator(&mut self, cx: &mut Context<Self>) {
        self.calculator.open = true;
        self.open(Tab::IpPlan, cx);
    }

    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.shown = shown;
        self.tab_shown(cx);
        cx.notify();
    }

    /// Whether a tab is the one being looked at.
    pub(crate) fn is_open(&self, tab: Tab) -> bool {
        self.shown && self.tab == tab
    }

    /// Some panels draw on the canvas while they are open.
    fn tab_shown(&mut self, cx: &mut Context<Self>) {
        let ends = self.path.clone().0.zip(self.path.1.clone()).filter(|_| self.is_open(Tab::Path));
        self.analysis.update(cx, |analysis, cx| analysis.set_path(ends, cx));
        self.show_route(cx);
        if self.is_open(Tab::Text) {
            self.text.stale = true;
        }
        self.refresh_compare(cx);
        // What it shows on the drawing goes with it.
        if !self.is_open(Tab::Health) {
            self.helps.update(cx, Helps::close);
        }
    }

    /// The list of what would help most, open or not.
    pub fn what_helps(&self) -> &Entity<Helps> {
        &self.helps
    }

    /// Opens Health with the list of what would help most.
    pub fn ask_what_helps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Tab::Health, cx);
        self.canvas.update(cx, |canvas, cx| {
            if canvas.is_stress_testing() {
                canvas.end_stress_test(cx);
            }
        });
        // Three or four lines at a time, where a table is content with less.
        cx.emit(PanelEvent::Grow(px(320.)));
        self.helps.update(cx, |helps, cx| helps.ask(window, cx));
        cx.notify();
    }

    fn design_changed(&mut self, cx: &mut Context<Self>) {
        self.refresh_compare(cx);
    }

    fn show_route(&mut self, cx: &mut Context<Self>) {
        let route = self.analysis.read(cx).path.clone().filter(|_| self.is_open(Tab::Path));
        self.canvas.update(cx, |canvas, cx| {
            if canvas.route.as_ref().map(Rc::as_ptr) != route.as_ref().map(Rc::as_ptr) {
                canvas.show_route(route, cx);
                cx.notify();
            }
        });
    }

    /// Fills in both ends of a path check from the selection.
    pub fn path_from_selection(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let chosen = session.selection();
        // In document order, so the same two always come out the same way round.
        let ids: Vec<Id> =
            session.document().devices.ids().filter(|id| chosen.contains(*id)).cloned().collect();
        if let [a, b] = &ids[..] {
            self.path = (Some(a.clone()), Some(b.clone()));
            self.tab_shown(cx);
            cx.notify();
        }
    }

    fn slot(&mut self, slot: Slot) -> &mut Option<Id> {
        match slot {
            Slot::PathFrom => &mut self.path.0,
            Slot::PathTo => &mut self.path.1,
            Slot::PairFrom => &mut self.pair.0,
            Slot::PairTo => &mut self.pair.1,
        }
    }

    fn fill(&mut self, slot: Slot, id: Id, cx: &mut Context<Self>) {
        *self.slot(slot) = Some(id);
        self.asking = None;
        self.choosing = None;
        self.tab_shown(cx);
        let pair = self.pair.0.clone().zip(self.pair.1.clone());
        self.analysis.update(cx, |analysis, cx| analysis.set_redundancy(pair, cx));
        cx.notify();
    }

    /// The canvas was clicked while a device was being asked for.
    pub fn picked(&mut self, id: &Id, cx: &mut Context<Self>) {
        if let Some(slot) = self.asking {
            self.fill(slot, id.clone(), cx);
        }
    }

    fn reveal(&self, ids: Vec<Id>, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.reveal(ids, cx));
    }

    /// Asks for a change to be worked out and shown.
    fn propose(&self, ask: Ask, cx: &mut Context<Self>) {
        self.session.update(cx, |_, cx| cx.emit(Event::Propose(ask)));
    }

    fn open_rack(&self, id: Id, cx: &mut Context<Self>) {
        cx.emit(PanelEvent::OpenRack(id));
    }

    fn edit(&self, label: &str, cx: &mut Context<Self>, edit: impl FnOnce(&mut Document)) -> bool {
        self.session.update(cx, |session, cx| session.edit(label, cx, edit))
    }

    fn choose(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let choices = document
            .devices
            .iter()
            .map(|d| Choice {
                key: d.id.to_string().into(),
                icon: Some(art(&d.device_type).icon()),
                title: display_name(d).to_owned().into(),
                detail: d.management_ip.clone().unwrap_or_default().into(),
                deep: false,
                also: String::new(),
            })
            .collect();
        let picker =
            cx.new(|cx| Picker::new(choices, "Choose a device", "No device is called that.", window, cx));
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let picked = cx.subscribe_in(&picker, window, move |this, _, event, window, cx| {
            if let PickerEvent::Picked(key) = event {
                this.fill(slot, Id::from(key.as_ref()), cx);
            }
            this.choosing = None;
            this.focus.focus(window, cx);
            cx.notify();
        });
        self.choosing = Some((slot, picker, picked));
        cx.notify();
    }

    /// A device to choose: by name, or by clicking it on the canvas.
    fn device_slot(&self, slot: Slot, label: &'static str, now: Option<&Id>, cx: &mut Context<Self>) -> Div {
        let document = self.session.read(cx).document();
        let device = now.and_then(|id| document.devices.get(id.as_str()));
        let name = device.map_or("Choose a device".to_owned(), |d| display_name(d).to_owned());
        let id = match slot {
            Slot::PathFrom => "path-from",
            Slot::PathTo => "path-to",
            Slot::PairFrom => "pair-from",
            Slot::PairTo => "pair-to",
        };
        let list = self.choosing.as_ref().filter(|(s, ..)| *s == slot).map(|(_, picker, _)| {
            deferred(
                anchored()
                    .anchor(Anchor::BottomLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(div().pb(px(4.)).child(picker.clone())),
            )
            .with_priority(1)
        });
        let asking = self.asking == Some(slot);
        div()
            .relative()
            .flex()
            .items_center()
            .gap_1()
            .children(list)
            .child(div().w(px(36.)).text_xs().text_color(cx.theme().muted_foreground).child(label))
            .child(
                Button::new(id)
                    .outline()
                    .small()
                    .w(px(180.))
                    .justify_between()
                    .dropdown_caret(true)
                    .label(name.clone())
                    .when_some(device, |b, d| b.icon(icon(art(&d.device_type).icon())))
                    .accessibility_label(format!("{label}: {name}"))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(slot, window, cx))),
            )
            .child(
                icon_button(
                    ElementId::Name(format!("{id}-canvas").into()),
                    Icon::Focus,
                    "Click it on the drawing",
                )
                .when(asking, |b| b.primary())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let on = this.asking != Some(slot);
                    this.asking = on.then_some(slot);
                    this.canvas.update(cx, |canvas, cx| {
                        canvas.asking = on.then(|| "Click a device on the drawing".into());
                        cx.notify();
                    });
                    cx.notify();
                })),
            )
    }

    fn count(&self, tab: Tab, cx: &App) -> Option<(usize, Option<Severity>)> {
        let document = self.session.read(cx).document();
        let analysis = self.analysis.read(cx);
        match tab {
            Tab::Inventory => Some((document.devices.len(), None)),
            Tab::Links => Some((document.links.len(), None)),
            Tab::IpPlan => Some((document.subnets.len(), None)),
            Tab::Vlans => Some((document.vlans.len(), None)),
            Tab::Racks => Some((document.racks.len(), None)),
            Tab::Places => Some((document.locations.len(), None)),
            Tab::Checks => {
                let worst = analysis.issues.iter().map(|i| i.severity()).max();
                Some((analysis.issues.len(), worst.filter(|s| *s > Severity::Info)))
            }
            Tab::Rules => {
                let broken = analysis.violations.len();
                (broken > 0).then_some((broken, Some(Severity::Error)))
            }
            _ => None,
        }
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, ink, ring, border) = (theme.muted_foreground, theme.foreground, theme.ring, theme.border);
        // A design without racks has nothing to say about them until someone asks.
        let racks = !self.session.read(cx).document().racks.is_empty() || self.tab == Tab::Racks;
        let shown = Tab::ALL.into_iter().filter(|tab| *tab != Tab::Racks || racks);
        let mark = Mark::new("mark");
        let tabs = shown.map(|tab| {
            let on = self.is_open(tab);
            let count = self.count(tab, cx).map(|(n, worst)| {
                let colour = worst.map_or(muted, |s| super::inspector::tone_of(s).colour(cx));
                div().font_family(MONO).text_size(px(10.5)).text_color(colour).child(n.to_string())
            });
            div()
                .id(tab.label())
                .tab_index(0)
                .role(Role::Tab)
                .aria_label(tab.label())
                .aria_selected(on)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .h_full()
                .px_2()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { ink } else { muted })
                .cursor_pointer()
                .border_1()
                .border_color(transparent_black())
                .hover(|el| el.text_color(ink))
                .focus_visible(|el| el.border_color(ring))
                .children(on.then(|| mark.here(tab.label()).top(px(-1.)).left_0().right_0().h(px(2.))))
                .child(tab.label())
                .children(count)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.is_open(tab) {
                        cx.emit(PanelEvent::Close);
                    } else {
                        this.open(tab, cx);
                    }
                }))
        });
        let filters = self.shown && matches!(self.tab, Tab::Inventory | Tab::Links | Tab::Racks);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(32.))
            .pr_1()
            .when(self.shown, |el| el.border_b_1().border_color(border))
            .child(
                div()
                    .id("tabs")
                    .role(Role::TabList)
                    .aria_label("Panels")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .child(mark.under(MarkLook::line(ink)))
                    .children(tabs.collect::<Vec<_>>()),
            )
            .when(filters, |el| {
                el.child(
                    div().w(px(170.)).flex_none().child(
                        Input::new(&self.filter)
                            .xsmall()
                            .cleanable(true)
                            .aria_label("Filter the table")
                            .prefix(icon(Icon::Search).xsmall().text_color(muted)),
                    ),
                )
            })
            .when(self.shown, |el| {
                el.child(
                    icon_button("close-panel", Icon::ChevronDown, "Hide the panel").xsmall().ml_1().on_click(
                        cx.listener(|_, _, _, cx| {
                            cx.emit(PanelEvent::Close);
                            cx.emit(PanelEvent::FocusCanvas);
                        }),
                    ),
                )
            })
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = self.shown.then(|| match self.tab {
            Tab::Inventory => self.inventory(window, cx),
            Tab::Links => self.links(window, cx),
            Tab::IpPlan if self.calculator.open => self.calculator(window, cx),
            Tab::IpPlan => self.ip_plan(window, cx),
            Tab::Vlans => self.vlans(window, cx),
            Tab::Racks => self.racks(window, cx),
            Tab::Places => self.places(window, cx),
            Tab::Checks => self.checks(window, cx),
            Tab::Health => self.health(window, cx),
            Tab::Rules => self.rules(window, cx),
            Tab::Path => self.path_check(window, cx),
            Tab::Text => self.next_text(window, cx),
            Tab::Compare => self.comparison(window, cx),
        });
        div()
            .id("panel")
            .track_focus(&self.focus)
            .tab_group()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .child(self.tabs(cx))
            .children(body.map(|body| {
                div()
                    .id("panel-body")
                    .role(Role::TabPanel)
                    .aria_label(self.tab.label())
                    .flex_1()
                    .min_h_0()
                    .child(body)
            }))
    }
}

/// What a panel shows when it is empty: a drawing, what is missing, what to do.
fn nothing(
    scene: nexmap_art::Scene,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let theme = if cx.theme().is_dark() { nexmap_art::Theme::Dark } else { nexmap_art::Theme::Light };
    let art = nexmap_art::scene_svg(scene, theme);
    let art = std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, art.into_bytes()));
    div()
        .id("nothing")
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_6()
                .min_h_full()
                .p_4()
                .child(img(art).w(px(168.)).h(px(112.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_1()
                        .max_w(px(320.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
                        .child(div().text_sm().text_color(cx.theme().muted_foreground).child(hint.into()))
                        .children(action.map(|a| div().pt_2().child(a))),
                ),
        )
        .into_any_element()
}

/// A bar of buttons under or over a panel's content.
fn bar(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(38.))
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
}

//! The palette of devices, and the design's layers.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Device as Art, Icon};
use nexmap_model::{DeviceType, Id, Layer};

use super::{
    fields::{self, Field, icon_button},
    hardware::{HARDWARE, Hardware},
    picker::Choice,
    session::{Event, Session},
    sprites::{Finish, Sprites},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    theme::MONO,
    ui::eyebrow,
};

const GROUPS: [(&str, &[DeviceType]); 6] = {
    use DeviceType::*;
    [
        ("Common", &[Router, Switch, Firewall, AccessPoint, Server, Cloud, EndUser, Generic]),
        ("Network", &[WirelessController, LoadBalancer, Modem, Isp]),
        ("Compute and storage", &[Vm, Container, Storage, Nas]),
        ("Endpoints", &[Laptop, Mobile, IpPhone, Printer, Iot, Camera]),
        ("Physical", &[Rack, PatchPanel, Ups]),
        (
            "Cloud",
            &[
                Vpc,
                CloudSubnet,
                InternetGateway,
                NatGateway,
                RouteTable,
                SecurityGroup,
                VpnGateway,
                Kubernetes,
                ManagedDb,
                ObjectStorage,
            ],
        ),
    ]
};

/// Other words people look for a device by.
fn also(kind: &DeviceType) -> &'static str {
    use DeviceType::*;
    match kind {
        EndUser => "pc computer workstation",
        Isp => "internet provider wan carrier",
        AccessPoint => "wifi wi-fi wireless ap",
        WirelessController => "wifi wi-fi wlc",
        LoadBalancer => "adc lb",
        IpPhone => "voip telephone",
        Mobile => "phone tablet smartphone",
        Iot => "sensor smart",
        Nas => "file share",
        Storage => "san disk array",
        Camera => "cctv",
        Kubernetes => "k8s cluster",
        ManagedDb => "database sql",
        ObjectStorage => "bucket blob s3",
        Vm => "virtual machine",
        Generic => "other box",
        Ups => "battery power",
        Firewall => "security",
        _ => "",
    }
}

pub fn art(kind: &DeviceType) -> Art {
    Art::from_slug(kind.as_str()).unwrap_or(Art::Generic)
}

/// Every device type, for picking one by typing.
pub fn choices() -> Vec<Choice> {
    let choice = |group: &'static str, kind: &DeviceType| Choice {
        key: kind.as_str().to_owned().into(),
        icon: art(kind).icon(),
        title: art(kind).label().into(),
        detail: group.into(),
        also: also(kind).into(),
    };
    GROUPS.iter().flat_map(|(group, kinds)| kinds.iter().map(|k| choice(group, k))).collect()
}

/// Every device type, with its icon, its name and other words for it.
pub fn device_types() -> impl Iterator<Item = (DeviceType, Icon, &'static str, &'static str)> {
    let kinds = GROUPS.iter().flat_map(|(_, kinds)| kinds.iter());
    kinds.map(|k| (k.clone(), art(k).icon(), art(k).label(), also(k)))
}

pub fn device_icon(kind: &DeviceType) -> Icon {
    art(kind).icon()
}

/// A device being dragged out of the palette.
#[derive(Clone)]
pub struct Carried {
    pub kind: DeviceType,
    pub hardware: Option<&'static Hardware>,
}

struct Ghost(Carried, Rc<RefCell<Sprites>>);

impl Render for Ghost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = self.1.borrow_mut().get(art(&self.0.kind), 72., window, cx);
        div().size(px(72.)).opacity(0.85).children(image.map(|i| img(i).size_full()))
    }
}

pub enum LibraryEvent {
    Add(Carried),
}

pub struct Library {
    session: Entity<Session>,
    search: Entity<InputState>,
    sprites: Rc<RefCell<Sprites>>,
    folded: Vec<&'static str>,
    layers_open: bool,
    scroll: ScrollHandle,
    pub(super) focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<LibraryEvent> for Library {}

impl Library {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search devices"));
        let typing = cx.subscribe(&search, |this, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                if let Some(first) = this.found(cx).into_iter().next() {
                    cx.emit(LibraryEvent::Add(first));
                }
            }
            _ => {}
        });
        let edits = cx.subscribe(&session, |_, _, event, cx| {
            if matches!(event, Event::Edited) {
                cx.notify();
            }
        });
        Self {
            session,
            search,
            sprites: Rc::default(),
            folded: Vec::new(),
            layers_open: true,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: [typing, edits],
        }
    }

    fn matches(text: &str, words: &[&str]) -> bool {
        words.iter().all(|w| text.contains(w))
    }

    /// What the search finds: device types, then hardware by name.
    fn found(&self, cx: &App) -> Vec<Carried> {
        let typed = self.search.read(cx).value().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        let kinds = GROUPS.iter().flat_map(|(_, kinds)| kinds.iter()).filter(|k| {
            let text = format!("{} {} {}", art(k).label(), k.as_str(), also(k)).to_lowercase();
            Self::matches(&text, &words)
        });
        let hardware = HARDWARE
            .iter()
            .filter(|h| Self::matches(&format!("{} {}", h.vendor, h.model).to_lowercase(), &words));
        kinds
            .map(|k| Carried { kind: k.clone(), hardware: None })
            .chain(hardware.map(|h| Carried { kind: h.device_type(), hardware: Some(h) }))
            .collect()
    }

    fn picture(&self, kind: &DeviceType, side: f32, window: &mut Window, cx: &App) -> Div {
        let image = self.sprites.borrow_mut().get(art(kind), side, window, cx);
        div().size(px(side)).flex_none().children(image.map(|i| img(i).size_full()))
    }

    /// A square for one type of device: its model, over its name.
    fn tile(
        &self,
        kind: &DeviceType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (hover, border, ring) = (theme.accent, theme.border, theme.ring);
        let label = art(kind).label();
        let carried = Carried { kind: kind.clone(), hardware: None };
        let (added, sprites) = (carried.clone(), self.sprites.clone());
        div()
            .id(SharedString::from(kind.as_str().to_owned()))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Add {label}"))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .pt_1p5()
            .pb_1p5()
            .px_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_grab()
            .hover(move |el| el.bg(hover).border_color(border))
            .focus_visible(move |el| el.border_color(ring))
            .child(self.picture(kind, 38., window, cx))
            .child(
                div()
                    .w_full()
                    .text_size(px(11.))
                    .line_height(px(13.))
                    .text_center()
                    .text_color(theme.foreground.opacity(0.85))
                    .child(label),
            )
            .on_drag(carried, move |carried, _, _, cx| {
                let (carried, sprites) = (carried.clone(), sprites.clone());
                cx.new(|_| Ghost(carried, sprites))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(LibraryEvent::Add(added.clone()))))
    }

    /// A row for a model of hardware, found by searching.
    fn hardware_row(
        &self,
        hardware: &'static Hardware,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (hover, ring, muted) = (theme.accent, theme.ring, theme.muted_foreground);
        let kind = hardware.device_type();
        let carried = Carried { kind: kind.clone(), hardware: Some(hardware) };
        let (added, sprites) = (carried.clone(), self.sprites.clone());
        div()
            .id(hardware.model)
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Add {} {}", hardware.vendor, hardware.model))
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_grab()
            .hover(move |el| el.bg(hover))
            .focus_visible(move |el| el.border_color(ring))
            .child(self.picture(&kind, 28., window, cx))
            .child(div().min_w_0().child(div().text_xs().truncate().child(hardware.model)).child(
                div().text_size(px(10.5)).truncate().text_color(muted).child(format!(
                    "{}, {}",
                    hardware.vendor,
                    hardware.summary()
                )),
            ))
            .on_drag(carried, move |carried, _, _, cx| {
                let (carried, sprites) = (carried.clone(), sprites.clone());
                cx.new(|_| Ghost(carried, sprites))
            })
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(LibraryEvent::Add(added.clone()))))
    }

    fn layer_row(
        &self,
        layer: &Layer,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = layer.id.clone();
        let edit = |label: &'static str, change: fn(&mut Layer)| {
            let (id, session) = (id.clone(), self.session.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                session.update(cx, |session, cx| {
                    session.edit(label, cx, |document| {
                        document.layers.update(id.as_str(), change);
                    })
                });
                audio::play(Sound::Toggle, cx);
            }
        };
        let (eye, eye_name) =
            if layer.visible { (Icon::Show, "Hide this layer") } else { (Icon::Hide, "Show this layer") };
        let (lock, lock_name) =
            if layer.locked { (Icon::Lock, "Unlock this layer") } else { (Icon::Unlock, "Lock this layer") };
        let quiet = cx.theme().muted_foreground;
        let on = |id: &Id, name: &str| ElementId::Name(format!("{name}-{id}").into());
        let session = self.session.clone();
        let only = self.session.read(cx).document().layers.len() == 1;
        let (up, down, gone, home) = (id.clone(), id.clone(), id.clone(), id.clone());
        div()
            .id(on(&id, "layer"))
            .flex()
            .items_center()
            .gap_0p5()
            .h(px(30.))
            .child(
                icon_button(on(&id, "eye"), eye, eye_name)
                    .xsmall()
                    .when(!layer.visible, |b| b.text_color(quiet))
                    .on_click(edit("Show or hide layer", |l| l.visible = !l.visible)),
            )
            .child(div().flex_1().min_w_0().child(fields::cell(
                &self.session,
                Field::LayerName,
                &layer.id,
                window,
                cx,
            )))
            .child(div().px_1().font_family(MONO).text_xs().text_color(quiet).child(count.to_string()))
            .child(
                icon_button(on(&id, "lock"), lock, lock_name)
                    .xsmall()
                    .when(!layer.locked, |b| b.text_color(quiet.opacity(0.6)))
                    .on_click(edit("Lock or unlock layer", |l| l.locked = !l.locked)),
            )
            .child(icon_button(on(&id, "more"), Icon::More, "More").xsmall().dropdown_menu(
                move |menu, _, _| {
                    let act = |id: &Id, run: fn(&mut Session, &Id, &mut Context<Session>) -> bool| {
                        let (id, session) = (id.clone(), session.clone());
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            session.update(cx, |s, cx| run(s, &id, cx));
                        }
                    };
                    menu.item(
                        PopupMenuItem::new("Move the selection here")
                            .on_click(act(&home, |s, id, cx| s.move_to_layer(id, cx))),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Move up").on_click(act(&up, |s, id, cx| s.move_layer(id, 1, cx))),
                    )
                    .item(
                        PopupMenuItem::new("Move down")
                            .on_click(act(&down, |s, id, cx| s.move_layer(id, -1, cx))),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Remove, and keep what is on it")
                            .disabled(only)
                            .on_click(act(&gone, |s, id, cx| s.remove_layer(id, cx))),
                    )
                },
            ))
    }
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let finish = if cx.theme().is_dark() { Finish::Dark } else { Finish::Light };
        self.sprites.borrow_mut().begin(finish, window, cx);
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let searching = !self.search.read(cx).value().trim().is_empty();

        let mut palette = div().flex().flex_col().gap_1().px_2().pb_3();
        if searching {
            let found = self.found(cx);
            let nothing = found.is_empty();
            let kinds: Vec<DeviceType> =
                found.iter().filter(|c| c.hardware.is_none()).map(|c| c.kind.clone()).collect();
            let hardware: Vec<&'static Hardware> = found.iter().filter_map(|c| c.hardware).collect();
            if !kinds.is_empty() {
                let tiles: Vec<_> =
                    kinds.iter().map(|k| self.tile(k, window, cx).into_any_element()).collect();
                palette = palette.child(grid().children(tiles));
            }
            if !hardware.is_empty() {
                palette = palette.child(div().px_1().pt_2().child(eyebrow("Hardware", cx)));
                for h in hardware {
                    palette = palette.child(self.hardware_row(h, window, cx));
                }
            }
            if nothing {
                palette = palette.child(
                    div()
                        .px_2()
                        .py_6()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .text_center()
                        .child(icon(Icon::Search).large().text_color(muted))
                        .child(div().pt_1().text_sm().child("No device is called that"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("Try a type, such as switch, or a model, such as R650."),
                        ),
                );
            }
        } else {
            for (group, kinds) in GROUPS {
                let folded = self.folded.contains(&group);
                let tiles: Vec<_> = if folded {
                    Vec::new()
                } else {
                    kinds.iter().map(|k| self.tile(k, window, cx).into_any_element()).collect()
                };
                palette = palette
                    .child(
                        div()
                            .id(group)
                            .tab_index(0)
                            .role(Role::Button)
                            .aria_label(group)
                            .aria_expanded(!folded)
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_1()
                            .pt_2()
                            .pb_0p5()
                            .cursor_pointer()
                            .rounded(cx.theme().radius)
                            .focus_visible(|el| el.border_1().border_color(cx.theme().ring))
                            .child(eyebrow(group, cx))
                            .child(
                                icon(if folded { Icon::ChevronRight } else { Icon::ChevronDown })
                                    .xsmall()
                                    .text_color(muted),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match this.folded.iter().position(|g| *g == group) {
                                    Some(i) => drop(this.folded.remove(i)),
                                    None => this.folded.push(group),
                                }
                                cx.notify();
                            })),
                    )
                    .when(!folded, |el| el.child(grid().children(tiles)));
            }
        }

        let document = self.session.read(cx).document().clone();
        let mut layers: Vec<Layer> = document.layers.iter().cloned().collect();
        // The layer on top of the drawing is at the top of the list.
        layers.sort_by(|a, b| b.order.total_cmp(&a.order));
        let rows: Vec<_> = if self.layers_open {
            let count = |id: &Id| document.devices.iter().filter(|d| d.layer_id == *id).count();
            layers.iter().map(|l| self.layer_row(l, count(&l.id), window, cx)).collect()
        } else {
            Vec::new()
        };

        div()
            .id("library")
            .track_focus(&self.focus)
            .tab_group()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .child(
                div().p_2().child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .aria_label("Search devices")
                        .prefix(icon(Icon::Search).small().text_color(muted)),
                ),
            )
            .child(
                div()
                    .id("palette")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(palette),
            )
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(border)
                    .px_2()
                    .py_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pl_1()
                            .child(
                                div()
                                    .id("layers")
                                    .tab_index(0)
                                    .role(Role::Button)
                                    .aria_label("Layers")
                                    .aria_expanded(self.layers_open)
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .child(
                                        icon(if self.layers_open {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        })
                                        .xsmall()
                                        .text_color(muted),
                                    )
                                    .child(eyebrow("Layers", cx))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.layers_open = !this.layers_open;
                                        cx.notify();
                                    })),
                            )
                            .child(icon_button("add-layer", Icon::Plus, "Add a layer").xsmall().on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.layers_open = true;
                                    this.session.update(cx, |session, cx| session.add_layer(cx));
                                }),
                            )),
                    )
                    .child(div().id("layer-rows").max_h(px(168.)).overflow_y_scroll().children(rows)),
            )
    }
}

fn grid() -> Div {
    div().grid().grid_cols(3).gap_0p5()
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType;

    use super::{GROUPS, choices};

    #[test]
    fn every_device_type_is_in_the_palette_once() {
        let mut listed: Vec<&str> = GROUPS.iter().flat_map(|(_, k)| k.iter()).map(|k| k.as_str()).collect();
        let mut all: Vec<&str> = DeviceType::ALL.iter().map(|k| k.as_str()).collect();
        listed.sort_unstable();
        all.sort_unstable();
        assert_eq!(listed, all);
        assert_eq!(choices().len(), 35);
    }
}

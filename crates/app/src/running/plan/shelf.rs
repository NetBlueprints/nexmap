//! The library: every kind of service NexMap knows, and machines for them to run on.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _, button::Button, input::Input, scroll::ScrollableElement as _,
    },
    *,
};
use nexmap_art::{Icon, Look};
use nexmap_model::DeviceType;
use nexmap_services::{Group, Kind, all, find, search};

use super::{
    screen::symbol,
    stage::{Carried, Ghost, What},
    view::{Plan, PlanEvent},
};
use crate::{assets::icon, tour::mark, ui::eyebrow};

/// What most people have, before all the rest.
const COMMON: [&str; 18] = [
    "docker",
    "proxmox-ve",
    "active-directory",
    "dns-server",
    "pi-hole",
    "traefik",
    "nextcloud",
    "samba",
    "home-assistant",
    "jellyfin",
    "immich",
    "vaultwarden",
    "postgresql",
    "mariadb",
    "grafana",
    "uptime-kuma",
    "gitea",
    "restic",
];

/// The groups, in the order the library shows them.
const GROUPS: [Group; 21] = [
    Group::Machines,
    Group::Containers,
    Group::Network,
    Group::Names,
    Group::Web,
    Group::Identity,
    Group::Storage,
    Group::Backup,
    Group::Databases,
    Group::Office,
    Group::Files,
    Group::Messaging,
    Group::Voice,
    Group::Security,
    Group::Monitoring,
    Group::Media,
    Group::Home,
    Group::Development,
    Group::Ai,
    Group::Games,
    Group::Other,
];

/// Machines that services run on, or that they hang on.
const MACHINES: [(DeviceType, Option<&str>, &str); 9] = [
    (DeviceType::Server, None, "Server"),
    (DeviceType::Server, Some("tower"), "Tower server"),
    (DeviceType::Nas, None, "Network storage"),
    (DeviceType::Router, None, "Router"),
    (DeviceType::Switch, None, "Switch"),
    (DeviceType::EndUser, None, "Computer"),
    (DeviceType::Ups, None, "UPS"),
    (DeviceType::Isp, None, "Internet line"),
    (DeviceType::Cloud, None, "Cloud"),
];

/// The library opens on this list by itself while a design has no machine.
const OF_MACHINES: &str = "machines";

/// A name as it is said, where there is little room.
fn short(name: &'static str) -> &'static str {
    const BRIEF: [(&str, &str); 10] = [
        ("Active Directory Domain Services", "Active Directory"),
        ("Active Directory Certificate Services", "AD Certificate Services"),
        ("Active Directory Federation Services", "AD Federation Services"),
        ("VMware vCenter Server", "vCenter"),
        ("KVM with libvirt", "KVM"),
        ("PowerDNS Authoritative Server", "PowerDNS"),
        ("Internet Information Services", "IIS"),
        ("Microsoft Entra Connect Sync", "Entra Connect"),
        ("Synology DiskStation Manager", "Synology DSM"),
        ("Synology Active Backup for Business", "Synology Active Backup"),
    ];
    BRIEF.iter().find(|(long, _)| *long == name).map_or(name, |(_, brief)| brief)
}

impl Plan {
    pub(super) fn shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let typed = self.library.read(cx).value().trim().to_owned();
        // Whoever begins without machines adds several, so they stay where they were found.
        self.machines_first |=
            self.design.count(|is| matches!(is, nexmap_running::plan::Is::Machine(_))) == 0;
        let bare = self.machines_first;
        let mut all_of_it = div().flex().flex_col().gap_1().px_2().pb_3();
        if typed.is_empty() {
            let machines = |this: &mut Self, el: Div, window: &mut Window, cx: &mut Context<Self>| {
                // Without one there is nothing to put a service on, so they are in sight.
                let open = this.open.contains(OF_MACHINES) != bare;
                let el = el.child(this.group_head(OF_MACHINES, "Machines", MACHINES.len(), open, cx));
                if open { el.child(this.machines(window, cx)) } else { el }
            };
            if bare {
                all_of_it = machines(self, all_of_it, window, cx);
            }
            let common: Vec<_> = COMMON.iter().filter_map(|slug| find(slug)).collect();
            all_of_it = all_of_it
                .child(div().px_1().pt_2().pb_0p5().child(eyebrow("Common", cx)))
                .child(self.tiles("common", &common, cx));
            if !bare {
                all_of_it = machines(self, all_of_it, window, cx);
            }
            for group in GROUPS {
                let kinds: Vec<_> = all().iter().filter(|k| k.group == group).collect();
                let open = self.open.contains(group.slug());
                all_of_it =
                    all_of_it.child(self.group_head(group.slug(), group.label(), kinds.len(), open, cx));
                if open {
                    all_of_it = all_of_it.child(self.tiles(group.slug(), &kinds, cx));
                }
            }
        } else {
            let found = search(&typed, 30);
            if !found.is_empty() {
                all_of_it = all_of_it.child(self.tiles("found", &found, cx));
            }
            let (hover, ring) = (cx.theme().accent, cx.theme().ring);
            let name = typed.clone();
            all_of_it = all_of_it.child(
                div()
                    .id("plan-own")
                    .debug_selector(|| "plan-own".into())
                    .role(Role::Button)
                    .aria_label(format!("Make “{typed}” yourself"))
                    .tab_index(0)
                    .mx_1()
                    .mt_2()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_dashed()
                    .border_color(cx.theme().input)
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .focus_visible(move |el| el.border_color(ring))
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .child(symbol("other", "other", 20., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(format!("Make “{typed}” yourself")))
                            .child(div().text_color(muted).child("With a picture of your own, if you like")),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.put(Err(name.clone()), None, cx);
                        this.library.update(cx, |input, cx| input.set_value("", window, cx));
                        this.focus.focus(window, cx);
                    })),
            );
        }
        div()
            .w(px(236.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .relative()
            .child(
                div()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        Input::new(&self.library)
                            .small()
                            .cleanable(true)
                            .aria_label("Search services")
                            .prefix(icon(Icon::Search).small().text_color(muted)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1p5()
                            .child(
                                Button::new("plan-people")
                                    .debug_selector(|| "plan-people".into())
                                    .outline()
                                    .small()
                                    .icon(icon(Icon::People))
                                    .label("People")
                                    .tooltip("Add a team, or one person")
                                    .on_click(cx.listener(|this, _, _, cx| this.add_people(cx))),
                            )
                            .child(
                                Button::new("plan-compose")
                                    .debug_selector(|| "plan-compose".into())
                                    .outline()
                                    .small()
                                    .flex_1()
                                    .icon(icon(Icon::Import))
                                    .label("Compose file")
                                    .tooltip("Read services from a Docker Compose file")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let on = this.landing().filter(|_| this.chosen.is_some());
                                        let target = on.and_then(|key| this.target_of(&key));
                                        cx.emit(PlanEvent::Compose(target));
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("plan-library").size_full().overflow_y_scrollbar().child(all_of_it)),
            )
            .child(mark("plan-library"))
    }

    fn group_head(
        &self,
        key: &'static str,
        name: &'static str,
        count: usize,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (muted, ring) = (cx.theme().muted_foreground, cx.theme().ring);
        div()
            .id(key)
            .debug_selector(move || format!("plan-group-{key}"))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("{name}, {count}"))
            .aria_expanded(open)
            .flex()
            .items_center()
            .gap_2()
            .px_1()
            .pt_2()
            .pb_0p5()
            .border_1()
            .border_color(transparent_black())
            .rounded(px(3.))
            .focus_visible(move |el| el.border_color(ring))
            .cursor_pointer()
            .child(eyebrow(name, cx))
            .child(div().ml_auto().text_size(px(10.5)).text_color(muted).child(count.to_string()))
            .child(
                icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })
                    .size(px(11.))
                    .text_color(muted),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open.remove(key) {
                    this.open.insert(key);
                }
                cx.notify();
            }))
    }

    fn tile(&self, id: SharedString, name: &'static str, cx: &App) -> Stateful<Div> {
        let theme = cx.theme();
        let (hover, border, ring) = (theme.accent, theme.border, theme.ring);
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || format!("plan-tile-{selector}"))
            .tab_index(0)
            .role(Role::Button)
            .aria_label(format!("Add {name}"))
            .flex()
            .flex_col()
            .items_center()
            .gap_1p5()
            .pt_2p5()
            .pb_1p5()
            .px_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(transparent_black())
            .cursor_grab()
            .hover(move |el| el.bg(hover).border_color(border))
            .focus_visible(move |el| el.border_color(ring))
    }

    fn name_under(name: &'static str, cx: &App) -> Div {
        div()
            .w_full()
            .text_size(px(10.5))
            .line_height(px(13.))
            .text_center()
            .text_color(cx.theme().foreground.opacity(0.85))
            .child(name)
    }

    fn tiles(&self, list: &'static str, kinds: &[&'static Kind], cx: &mut Context<Self>) -> Div {
        div().grid().grid_cols(3).gap_0p5().children(
            kinds
                .iter()
                .map(|kind| {
                    let kind: &'static Kind = kind;
                    self.tile(format!("{list}-{}", kind.slug).into(), kind.name, cx)
                        .tooltip(crate::home::pieces::tip(kind.what))
                        .child(symbol(kind.slug, kind.group.slug(), 26., cx))
                        .child(Self::name_under(short(kind.name), cx))
                        .on_drag(Carried(What::Service(kind)), |carried, grabbed, _, cx| {
                            let name = match &carried.0 {
                                What::Service(kind) => kind.name.into(),
                                What::Machine(.., name) => name.clone(),
                            };
                            cx.new(|_| Ghost(name, grabbed))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.put(Ok(kind), None, cx)))
                })
                .collect::<Vec<_>>(),
        )
    }

    fn machines(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tiles: Vec<_> = MACHINES
            .iter()
            .enumerate()
            .map(|(i, (kind, look, name))| {
                let art = nexmap_art::Device::from_slug(kind.as_str()).unwrap_or(nexmap_art::Device::Generic);
                let image = self.sprites.borrow_mut().get(Look::named(art, *look), 34., window, cx);
                let (added, carried) = (kind.clone(), kind.clone());
                let look = *look;
                self.tile(format!("machine-{i}").into(), name, cx)
                    .child(div().size(px(34.)).children(image.map(|i| img(i).size_full())))
                    .child(Self::name_under(name, cx))
                    .on_drag(
                        Carried(What::Machine(carried, look, (*name).into())),
                        |carried, grabbed, _, cx| {
                            let name = match &carried.0 {
                                What::Service(kind) => kind.name.into(),
                                What::Machine(.., name) => name.clone(),
                            };
                            cx.new(|_| Ghost(name, grabbed))
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.add_machine(added.clone(), look, cx)))
            })
            .collect();
        div().grid().grid_cols(3).gap_0p5().children(tiles)
    }
}

//! Pictures of Plan, in both arrangements.

use gpui_kit::{AnyView, App, AppContext as _, Context, Entity, Window};
use nexmap_model::{Device, DeviceType, Document};
use nexmap_running::{
    examples,
    plan::{Arranged, Ask, Key, add_service},
};
use nexmap_services::find;

use super::{sheet::Symbols, view::Plan};
use crate::{
    editor::Session,
    frames::Shot,
    shell::{Shell, Side},
};

type Then = fn(&mut Plan, &mut Window, &mut Context<Plan>);

fn shown(make: fn() -> Document, then: Then) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        let shell = cx.new(|cx| Shell::over(make(), window, cx));
        shell.update(cx, |shell, cx| shell.turn_to(Side::Services, window, cx));
        if let Some(view) = shell.read(cx).running() {
            view.read(cx).plan().clone().update(cx, |plan, cx| {
                plan.weigh_now();
                then(plan, window, cx);
            });
        }
        shell.into()
    }
}

/// The view with a design in it, for timing it.
pub fn turning(large: bool, by_need: bool, window: &mut Window, cx: &mut App) -> Entity<Plan> {
    let document = if large { examples::large(200, 600) } else { examples::office() };
    let session = cx.new(|_| Session::new(document));
    cx.new(|cx| {
        let mut plan = Plan::new(session, window, cx);
        if by_need {
            plan.turn(Arranged::ByNeed, cx);
        }
        plan
    })
}

fn choose(plan: &mut Plan, name: &str, cx: &mut Context<Plan>) {
    let key = plan.key_of(name);
    plan.choose_key(key, cx);
}

fn ask(plan: &mut Plan, name: &str, late: bool, cx: &mut Context<Plan>) {
    if let Some(key) = plan.key_of(name) {
        plan.ask_keys(vec![key], cx);
    }
    if let Some(ask) = &mut plan.ask {
        let last = ask.moments(&plan.design).last().map_or(0., |m| m.minute);
        *ask = Ask { minute: if late { last } else { 0. }, ..ask.clone() };
    }
}

fn near(plan: &mut Plan, name: &str, scale: f32) {
    let spot = plan.key_of(name).and_then(|k| plan.design.at(&k)).and_then(|i| plan.sheet.find(i).copied());
    plan.near = spot.map(|s| ((s.at[0] + s.at[2] / 2., s.at[1] + s.at[3] / 2.), scale));
}

fn add(plan: &mut Plan, on: &str, typed: &str, window: &mut Window, cx: &mut Context<Plan>) {
    choose(plan, on, cx);
    plan.start_adding(window, cx);
    if let Some(adding) = &plan.adding {
        let typed = typed.to_owned();
        adding.typed.update(cx, |input, cx| input.set_value(typed, window, cx));
    }
}

/// The office with a service that has just been added, and nothing of it accepted.
fn suggested() -> Document {
    let mut document = examples::office();
    let on = document.services.iter().find(|s| s.name == "Traefik").and_then(|s| s.runs_on.first().cloned());
    if let Some(kind) = find("gitea") {
        add_service(&mut document, Ok(kind), on.as_ref());
    }
    document
}

/// Two services with pictures of their own: a round bright one, and a wide dark one.
fn own_pictures() -> Document {
    const ROUND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><circle cx="48" cy="48" r="46" fill="#f2a33a"/><path d="M2 54c14-12 26-12 40-2s30 12 52-4a46 46 0 0 1-92 6z" fill="#2f8f83"/><path d="M8 70c14-8 26-7 38 0s26 7 40-2a46 46 0 0 1-78 2z" fill="#184f5a"/><circle cx="62" cy="30" r="11" fill="#fff4d8"/></svg>"##;
    const DARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 192 80"><path d="M4 76V26L44 4l40 22v50H60V46H28v30z" fill="#1b1f3b"/><path d="M96 76V14h22v24h26V14h22v62h-22V56h-26v20z" fill="#1b1f3b"/><path d="M174 58h16v18h-16z" fill="#c8323f"/></svg>"##;
    let mut document = examples::office();
    for (name, drawing) in [("Handbook", DARK), ("Invoices", ROUND)] {
        let source = nexmap_images::Source::Bytes(drawing.as_bytes().to_vec());
        let id = document.services.iter().find(|s| s.name == name).map(|s| s.id.clone());
        if let (Some(id), Ok((picture, _))) = (id, crate::pictures::take(source, &Default::default())) {
            document.set_picture(&id, Some(&picture));
        }
    }
    document
}

/// The office after a table came in, with names that nobody has explained yet.
fn from_a_table() -> Document {
    use nexmap_model::{Need, StartOrder};
    let mut document = examples::office();
    let mut say = |name: &str, needs: &[&str], on: Option<&str>| {
        let Some(id) = document.services.iter().find(|s| s.name == name).map(|s| s.id.clone()) else {
            return;
        };
        document.services.update(id.as_str(), |s| {
            s.needs.extend(needs.iter().map(|n| Need { named: Some((*n).into()), ..Need::new([]) }));
            (s.start_order, s.priority) = (Some(StartOrder::Soon), Some("P2".into()));
            if on.is_some() {
                s.runs_on.clear();
                s.runs_on_named = on.map(str::to_owned);
            }
        });
    };
    say("Handbook", &["DB old", "AD"], Some("Hots 2"));
    say("Passwords", &["AD"], None);
    say("Invoices", &["db old"], None);
    document
}

fn blank() -> Document {
    Document::new("My services")
}

fn large() -> Document {
    examples::large(60, 540)
}

/// What a picture is called, its design, how large the window is, and what is done first.
type Pictured = (&'static str, fn() -> Document, (f32, f32), Then);

pub fn shots() -> Vec<Shot> {
    const WIDE: (f32, f32) = (1440., 900.);
    const SMALL: (f32, f32) = (880., 600.);
    let office = examples::office as fn() -> Document;
    let all: Vec<Pictured> = vec![
        ("01-office", office, WIDE, |_, _, _| {}),
        ("02-service", office, WIDE, |p, _, cx| choose(p, "Nextcloud", cx)),
        ("03-ups-at-once", office, WIDE, |p, _, cx| ask(p, "Wall sockets", false, cx)),
        ("04-ups-empty", office, WIDE, |p, _, cx| ask(p, "Wall sockets", true, cx)),
        ("05-database", office, WIDE, |p, _, cx| ask(p, "PostgreSQL", false, cx)),
        ("06-adding", office, WIDE, |p, w, cx| add(p, "apps-1", "gi", w, cx)),
        ("07-suggested", suggested, WIDE, |p, _, cx| choose(p, "Gitea", cx)),
        ("08-own-pictures", own_pictures, WIDE, |p, _, cx| {
            choose(p, "Handbook", cx);
            p.picturing = true;
        }),
        ("08-own-pictures-close", own_pictures, WIDE, |p, _, _| near(p, "Invoices", 1.9)),
        ("08-own-pictures-off", own_pictures, WIDE, |p, _, cx| ask(p, "MariaDB", false, cx)),
        ("09-empty", examples::bare, WIDE, |_, _, _| {}),
        ("09-blank", blank, WIDE, |_, _, _| {}),
        ("10-home", examples::home, WIDE, |_, _, _| {}),
        ("11-large", large, WIDE, |_, _, _| {}),
        ("12-large-near", large, WIDE, |p, _, cx| {
            choose(p, "esx-a01-vm1", cx);
            near(p, "esx-a01-vm1", 0.95);
        }),
        ("13-library-search", office, WIDE, |p, w, cx| {
            p.library.update(cx, |input, cx| input.set_value("ba", w, cx));
        }),
        ("14-close", office, WIDE, |p, _, _| near(p, "Collabora", 2.2)),
        ("15-small", office, SMALL, |p, _, cx| choose(p, "Nextcloud", cx)),
        ("16-small-asked", office, SMALL, |p, _, cx| ask(p, "Host 2", false, cx)),
        ("17-machine", office, WIDE, |p, _, cx| choose(p, "Host 2", cx)),
        ("17-storage", nexmap_running::sizes::lab, (1440., 1400.), |p, _, cx| choose(p, "cellar", cx)),
        ("17-reached", nexmap_running::sizes::lab, (1440., 1400.), |p, _, cx| choose(p, "Immich", cx)),
        ("17-share", nexmap_running::sizes::lab, (1440., 1400.), |p, _, cx| choose(p, "films", cx)),
        ("18-people", office, WIDE, |p, _, cx| choose(p, "Sales", cx)),
        ("19-choosing", office, WIDE, |p, w, cx| {
            choose(p, "Paperless", cx);
            if let Some(key) = p.picked.last().cloned() {
                p.pick(super::pick::Purpose::Needs(key), w, cx);
            }
        }),
        ("20-need-office", office, WIDE, |p, _, cx| p.turn(Arranged::ByNeed, cx)),
        ("21-need-service", office, WIDE, |p, _, cx| {
            p.turn(Arranged::ByNeed, cx);
            choose(p, "Nextcloud", cx);
        }),
        ("22-need-database", office, WIDE, |p, _, cx| {
            p.turn(Arranged::ByNeed, cx);
            ask(p, "PostgreSQL", false, cx);
        }),
        ("23-need-home", examples::home, WIDE, |p, _, cx| p.turn(Arranged::ByNeed, cx)),
        ("24-need-large", large, WIDE, |p, _, cx| p.turn(Arranged::ByNeed, cx)),
        ("26-ups", office, WIDE, |p, _, cx| choose(p, "Rack UPS", cx)),
        ("27-several", office, WIDE, |p, _, cx| {
            p.picked = ["Handbook", "Passwords", "Paperless"].iter().filter_map(|n| p.key_of(n)).collect();
            let last = p.picked.last().and_then(|k: &Key| p.design.at(k));
            (p.chosen, p.also) =
                (last, p.picked.iter().filter_map(|k| p.design.at(k)).filter(|i| Some(*i) != last).collect());
            cx.notify();
        }),
        ("33-names", from_a_table, WIDE, |_, _, _| {}),
        ("33-names-small", from_a_table, SMALL, |_, _, _| {}),
        ("33-names-service", from_a_table, (1440., 1300.), |p, _, cx| choose(p, "Handbook", cx)),
        ("33-names-choosing", from_a_table, WIDE, |p, w, cx| {
            p.pick(super::pick::Purpose::Named("AD".into()), w, cx);
        }),
        ("28-kept", office, WIDE, |p, _, cx| {
            choose(p, "PostgreSQL", cx);
            p.shut = ["needs", "used", "where"].into();
        }),
    ];
    let mut out: Vec<Shot> = all
        .into_iter()
        .flat_map(|(name, make, (w, h), then)| Shot::both(&format!("plan-{name}"), w, h, shown(make, then)))
        .collect();
    for (name, then) in
        [("rest", (|_, _, _| {}) as Then), ("asked", |p, _, cx| ask(p, "Wall sockets", true, cx))]
    {
        let made = shown(office, then);
        let build = move |window: &mut Window, cx: &mut App| {
            crate::settings::change(cx, |s| s.text = crate::settings::TextSize::Larger);
            made(window, cx)
        };
        out.extend(Shot::both(&format!("plan-text-larger-{name}-least"), 880., 480., build));
    }
    out.extend(Shot::both("plan-29-compose", WIDE.0, WIDE.1, compose));
    out.extend(Shot::both("plan-31-typed", WIDE.0, WIDE.1, typed));
    let first = typing(nexmap_running::sizes::home, "");
    out.extend(Shot::both("plan-31-typed-first", 1280., 800., first));
    let pasted = "**My network**\n- Router (192.168.8.1): router, by the stairs\n  - Desk 192.168.8.20: PC, 16 GB, wired\n  - Printer: printer, wifi\n  - Closet: swich, 5 ports\n    - NAS, 192.168.8.10, synology, 2x 8 TB\n";
    out.extend(Shot::both(
        "plan-31-typed-pasted",
        1280.,
        800.,
        typing(|| nexmap_model::Document::new("Typed"), pasted),
    ));
    out.extend(Shot::both("plan-31-typed-small", 680., 640., typed));
    out.extend(Shot::both("plan-30-symbols", 1440., 2050., |_, cx| cx.new(|_| Symbols).into()));
    out
}

/// The window for typing in a list, over a design, with this in it.
fn typing(
    make: fn() -> nexmap_model::Document,
    text: &'static str,
) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone {
    move |window, cx| {
        let shell = cx.new(|cx| Shell::over(make(), window, cx));
        shell.update(cx, |shell, cx| shell.turn_to(Side::Services, window, cx));
        let later = shell.clone();
        window.defer(cx, move |window, cx| {
            let Some(session) = later.read(cx).running().map(|r| r.read(cx).plan().read(cx).session.clone())
            else {
                return;
            };
            let view = cx.new(|cx| crate::running::TypedView::new(session, window, cx));
            view.update(cx, |view, cx| view.set_text(text, window, cx));
            later.update(cx, |shell, cx| shell.put_over(view, window, cx));
        });
        shell.into()
    }
}

/// A lab typed as a list.
fn typed(window: &mut Window, cx: &mut App) -> AnyView {
    const TEXT: &str = "HOME 20 10.0.20.0/24: reaches SERVERS, internet\nSERVERS 30 10.0.30.0/24: reaches internet\n\nInternet > gate > core\ngate 10.0.10.1: firewall, OPNsense 26.7, 1G/500M\ncore: switch, 8x 2.5G, 2x SFP+ 10G\n  den 10.0.20.15: workstation, vlan 20, 32 GB\n  hall: access point, PoE, Wi-Fi Home HOME\n  ridge 10.0.10.20: server, Proxmox, port SFP+1, 10G\n    Caddy 10.0.30.2: open, 443/tcp\n    Immich 10.0.30.14: needs pictures, open through Caddy\n    Grafana: needs figures\n  cellar 10.0.30.5: NAS, 4x 12 TB disks\n    pictures: NFS";
    typing(|| nexmap_model::Document::new("Typed"), TEXT)(window, cx)
}

/// A Compose file with a password in it, looked at.
fn compose(window: &mut Window, cx: &mut App) -> AnyView {
    const TEXT: &str = "name: paperless\nservices:\n  paperless:\n    image: ghcr.io/paperless-ngx/paperless-ngx:2.14\n    depends_on: [db, broker]\n    ports: [\"8000:8000\"]\n    volumes: [\"/mnt/nas/paper:/usr/src/paperless/media\"]\n    environment:\n      PAPERLESS_DBPASS: not-kept\n  db:\n    image: postgres:17\n    volumes: [\"/srv/db:/var/lib/postgresql/data\"]\n  broker:\n    image: redis:7\n  scan-watch:\n    image: registry.example.net/tools/scan-watch:1\n    depends_on: [paperless]\n";
    // With a file server, on which a folder of the file may be.
    let mut home = examples::home();
    if let Some(layer) = home.layers.at(0).map(|l| l.id.clone()) {
        let nas = Device::new(DeviceType::Nas, 900., 500., layer);
        home.devices.insert(Device { name: "NAS".into(), ..nas });
    }
    let shell = cx.new(|cx| Shell::over(home, window, cx));
    shell.update(cx, |shell, cx| shell.turn_to(Side::Services, window, cx));
    let later = shell.clone();
    window.defer(cx, move |window, cx| {
        let Some(session) = later.read(cx).running().map(|r| r.read(cx).plan().read(cx).session.clone())
        else {
            return;
        };
        let view = cx.new(|cx| super::ComposeView::new(session, None, window, cx));
        view.update(cx, |view, cx| view.set_text(TEXT.into(), window, cx));
        later.update(cx, |shell, cx| shell.put_over(view, window, cx));
    });
    shell.into()
}

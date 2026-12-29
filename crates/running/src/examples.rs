//! Two designs written down as somebody who looks after them would: the house and the office
//! of [`crate::samples`], with all that runs there. People may start from one, so they hold
//! together, and everything in them is invented.

use nexmap_model::{
    Device, DeviceType, Document, Id, Need, Person, PersonKind, PowerFeed, Protocol, Service, ServicePort,
    Target,
};
use nexmap_services::all;

use crate::samples::{self, Making};

/// An example to start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Example {
    Home,
    Office,
}

impl Example {
    pub const ALL: [Self; 2] = [Self::Home, Self::Office];

    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "A home",
            Self::Office => "An office of 30",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Home => "One server with films, photos and lights, and who uses them",
            Self::Office => "Two hosts, a file server, 50 services, and what they need",
        }
    }

    pub fn document(self) -> Document {
        match self {
            Self::Home => home(),
            Self::Office => office(),
        }
    }
}

/// What a person writes down about a service.
#[derive(Clone, Copy, Default)]
struct Words {
    data: &'static str,
    backup: &'static str,
    restart: &'static str,
    text: &'static str,
}

struct Writing {
    m: Making,
    /// What has been made, by the order it was made in.
    made: Vec<Target>,
    /// Who is at which device.
    seats: Vec<(&'static str, &'static str)>,
}

impl Writing {
    fn new(document: Document) -> Self {
        let layer = document.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        let mut m = Making { d: document, layer };
        m.d.services.retain(|_| false);
        m.d.people.retain(|_| false);
        Self { m, made: Vec::new(), seats: Vec::new() }
    }

    fn keep(&mut self, target: Target) -> usize {
        self.made.push(target);
        self.made.len() - 1
    }

    fn id(&self, made: usize) -> Id {
        self.made[made].id.clone().unwrap_or_default()
    }

    /// A machine that is there, with what runs it.
    fn machine(&mut self, name: &str, system: &str, address: &str) -> usize {
        let Some(id) = self.m.id(name) else { return self.keep(Target::internet()) };
        self.m.d.devices.update(id.as_str(), |d| d.management_ip = Some(address.into()));
        let made = self.keep(Target::device(id));
        if system.is_empty() { made } else { self.host(made, system, "", "") }
    }

    /// Something of somebody else's on the internet.
    fn cloud(&mut self, name: &str) -> usize {
        let named = self.m.d.locations.iter().find(|l| l.name == "On the internet").map(|l| l.id.clone());
        let place = named.unwrap_or_else(|| self.m.room("On the internet"));
        self.m.add(DeviceType::Cloud, None, name, &place, 0.);
        self.m.link(("Fibre line", None), name, "Internet");
        let id = self.m.id(name).unwrap_or_default();
        self.keep(Target::device(id))
    }

    /// Something that others run on.
    fn host(&mut self, on: usize, slug: &str, name: &str, address: &str) -> usize {
        self.put(on, slug, name, 0, address)
    }

    /// A service, with its first port.
    fn run(&mut self, on: usize, slug: &str, name: &str, port: u16) -> usize {
        self.put(on, slug, name, port, "")
    }

    fn put(&mut self, on: usize, slug: &str, name: &str, port: u16, address: &str) -> usize {
        let name = if name.is_empty() { crate::plan::kind_name(slug) } else { name };
        let udp = [53, 67, 123, 514, 1812, 5060, 51820].contains(&port);
        let protocol = if udp { Protocol::Udp } else { Protocol::Tcp };
        let made = Service {
            kind: Some(slug.into()),
            runs_on: vec![self.made[on].clone()],
            ports: (port > 0).then(|| ServicePort::new(port, protocol)).into_iter().collect(),
            address: (!address.is_empty()).then(|| address.into()),
            ..Service::new(name)
        };
        let target = Target::service(made.id.clone());
        self.m.d.services.insert(made);
        self.keep(target)
    }

    fn need(&mut self, thing: usize, any: &[usize], what: &str) {
        let targets: Vec<Target> = any.iter().map(|i| self.made[*i].clone()).collect();
        let kind = targets.first().and_then(Target::service_id);
        let kind = kind.and_then(|id| self.m.d.services.get(id.as_str())?.kind.clone());
        let own = kind.as_deref().map(crate::plan::purpose) != Some(what);
        let need = Need { role: kind, notes: own.then(|| what.to_owned()), ..Need::new(targets) };
        let id = self.id(thing);
        self.m.d.services.update(id.as_str(), |s| s.needs.push(need));
    }

    fn people(&mut self, name: &str, count: u32, uses: &[usize]) {
        let seat = self.seats.iter().find(|s| s.0 == name).and_then(|s| self.m.id(s.1));
        let made = Person {
            devices: seat.into_iter().collect(),
            size: (count > 1).then_some(count),
            needs: uses.iter().map(|i| Need::new([self.made[*i].clone()])).collect(),
            ..Person::new(name, if count > 1 { PersonKind::Team } else { PersonKind::Person })
        };
        self.m.d.people.insert(made);
    }

    fn note(&mut self, thing: usize, words: Words) {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let id = self.id(thing);
        self.m.d.services.update(id.as_str(), |s| {
            (s.data, s.backup) = (some(words.data), some(words.backup));
            (s.start, s.notes) = (some(words.restart), some(words.text));
        });
    }

    /// Somebody who looks after everything, and the night's backup, for what says nothing of
    /// its own.
    fn kept(&mut self, who: &str, (backup, words): (usize, &str), but: &[usize]) {
        let who = self.m.d.people.iter().find(|p| p.name == who).map(|p| p.id.clone());
        let but: Vec<Id> = but.iter().map(|i| self.id(*i)).collect();
        let backup = self.made[backup].clone();
        for id in self.m.d.services.ids().cloned().collect::<Vec<_>>() {
            if but.contains(&id) {
                continue;
            }
            self.m.d.services.update(id.as_str(), |s| {
                s.keepers.extend(who.clone());
                if s.data.is_some() {
                    s.backup.get_or_insert_with(|| words.into());
                    s.backup_to = vec![backup.clone()];
                    s.start.get_or_insert_with(|| "Start it from the page of its host.".into());
                }
            });
        }
    }
}

/// With its machines and cables on the diagram too, for whoever goes there.
fn drawn(mut document: Document) -> Document {
    nexmap_rack::onto_diagram::plan(&document).apply(&mut document);
    nexmap_plan::layout::auto_layout(&mut document, None);
    document
}

fn data(data: &'static str) -> Words {
    Words { data, ..Words::default() }
}

/// The office, with fifty services for thirty people.
pub fn office() -> Document {
    let mut sample = samples::office();
    let place = |d: &Document, name: &str| d.locations.iter().find(|l| l.name == name).map(|l| l.id.clone());
    let reception = place(&sample, "Reception").unwrap_or_default();
    let layer = sample.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let camera = Device {
        name: "Entrance".into(),
        location_id: Some(reception),
        watts: Some(6.),
        ..Device::new(DeviceType::Camera, 0., 0., layer)
    };
    sample.devices.insert(camera);
    let mut m = Writing::new(sample);
    m.m.link(("Switch 2", Some(32)), "Entrance", "Ethernet");
    if let Some(ups) = m.m.id("Rack UPS") {
        m.m.d.devices.update(ups.as_str(), |d| d.battery_wh = Some(350.));
    }
    // Both strips on the UPS, and every cord in one of them.
    for id in m.m.d.devices.ids().cloned().collect::<Vec<_>>() {
        let is_ups = |d: &Device| d.device_type == DeviceType::Ups;
        if m.m
            .d
            .devices
            .get(id.as_str())
            .is_some_and(|d| d.rack_id.is_some() && (d.power_feed.is_some() || is_ups(d)))
        {
            m.m.d.devices.update(id.as_str(), |d| d.power_feed = Some(PowerFeed::A));
        }
    }

    let host1 = m.machine("Host 1", "proxmox-ve", "10.20.0.11");
    let dc1 = m.host(host1, "windows-server", "dc-1", "10.20.0.21");
    let ad1 = m.run(dc1, "active-directory", "Accounts and sign-in", 389);
    let dns1 = m.run(dc1, "windows-dns", "DNS", 53);
    m.run(dc1, "windows-dhcp", "Addresses", 67);
    let nps = m.run(dc1, "windows-nps", "Wi-Fi sign-in", 1812);
    let prints = m.host(host1, "windows-server", "print-1", "10.20.0.24");
    let print = m.run(prints, "windows-print-server", "Printing", 445);
    let papercut = m.run(prints, "papercut", "PaperCut", 9191);
    let doors_vm = m.host(host1, "windows-server", "doors-1", "10.20.40.10");
    let doors = m.run(doors_vm, "access-control", "Doors", 443);
    let cameras = m.run(doors_vm, "milestone-xprotect", "Cameras", 7563);
    let mon = m.host(host1, "linux-server", "mon-1", "10.20.0.30");
    let mon_docker = m.host(mon, "docker", "Docker", "");
    let prom = m.run(mon_docker, "prometheus", "Prometheus", 9090);
    let grafana = m.run(mon_docker, "grafana", "Grafana", 3000);
    let alerts = m.run(mon_docker, "alertmanager", "Alertmanager", 9093);
    let kuma = m.run(mon_docker, "uptime-kuma", "Uptime Kuma", 3001);
    let loki = m.run(mon_docker, "loki", "Loki", 3100);
    let ntfy = m.run(mon_docker, "ntfy", "Notices", 8080);
    let unifi = m.run(mon, "unifi-network", "Wi-Fi control", 8443);

    let host2 = m.machine("Host 2", "proxmox-ve", "10.20.0.12");
    let dc2 = m.host(host2, "windows-server", "dc-2", "10.20.0.22");
    let ad2 = m.run(dc2, "active-directory", "Accounts and sign-in", 389);
    let dns2 = m.run(dc2, "windows-dns", "DNS", 53);
    let apps = m.host(host2, "linux-server", "apps-1", "10.20.0.31");
    let docker = m.host(apps, "docker", "Docker", "");
    let traefik = m.run(docker, "traefik", "Traefik", 443);
    let sso = m.run(docker, "authentik", "One sign-in", 9000);
    let cloud = m.run(docker, "nextcloud", "Nextcloud", 8081);
    let office = m.run(docker, "collabora-online", "Collabora", 9980);
    let invoices = m.run(docker, "invoice-ninja", "Invoices", 8082);
    let handbook = m.run(docker, "bookstack", "Handbook", 6875);
    let vault = m.run(docker, "vaultwarden", "Passwords", 8083);
    let tickets = m.run(docker, "zammad", "Help desk", 8084);
    let gear = m.run(docker, "snipe-it", "Equipment", 8085);
    let paper = m.run(docker, "paperless-ngx", "Paperless", 8000);
    let sql = m.host(host2, "linux-server", "db-1", "10.20.0.32");
    let postgres = m.run(sql, "postgresql", "PostgreSQL", 5432);
    let maria = m.run(sql, "mariadb", "MariaDB", 3306);
    let redis = m.run(sql, "redis", "Redis", 6379);
    let pbx = m.host(host2, "linux-server", "phones-1", "10.20.20.10");
    let phones = m.run(pbx, "three-cx", "Phones", 5060);

    let files = m.machine("File server", "truenas", "10.20.0.15");
    let shares = m.run(files, "samba", "Shared folders", 445);
    let nfs = m.run(files, "nfs-server", "Folders for hosts", 2049);
    let s3 = m.run(files, "minio", "Object store", 9002);
    let scrub = m.run(files, "scrutiny", "Disk health", 8086);

    let back = m.machine("Backup host", "linux-server", "10.20.0.16");
    let pbs = m.run(back, "proxmox-backup-server", "Machine backups", 8007);
    m.run(back, "restic-rest-server", "File backups", 8000);
    m.run(back, "nut", "UPS watch", 3493);

    let wall = m.machine("Firewall", "opnsense", "10.20.0.1");
    m.run(wall, "unbound", "Outside names", 53);
    let vpn = m.run(wall, "wireguard", "Way in from home", 51820);
    let crowd = m.run(wall, "crowdsec", "CrowdSec", 8088);
    m.run(wall, "chrony", "Time", 123);
    m.machine("Switch 1", "", "10.20.0.2");
    m.machine("Switch 2", "", "10.20.0.3");

    m.machine("Wi-Fi", "", "10.20.0.41");
    let printer = m.machine("Printer", "", "10.20.10.50");
    m.machine("Door reader", "", "10.20.40.21");
    let camera = m.machine("Entrance", "", "10.20.40.31");
    m.machine("Phone", "", "10.20.20.21");
    m.machine("Welcome sign", "", "10.20.30.60");

    let ms = m.cloud("Microsoft 365");
    let mail = m.run(ms, "exchange-online", "Mail", 0);
    let teams = m.run(ms, "microsoft-teams", "Teams", 0);
    m.run(ms, "entra-id", "Entra ID", 0);
    m.run(ms, "sharepoint-online", "SharePoint", 0);
    let web = m.cloud("Others");
    m.run(web, "cloudflare-dns", "Our web address", 0);
    m.run(web, "backblaze-b2", "Copies elsewhere", 0);
    let trunk = m.run(web, "sip-provider", "Phone line", 0);
    let site = m.run(web, "wordpress", "Website", 0);

    m.need(ad1, &[dns1, dns2], "Names");
    m.need(ad2, &[dns1, dns2], "Names");
    for thing in [shares, print, papercut, nps, sso, doors, cameras] {
        m.need(thing, &[ad1, ad2], "Accounts");
    }
    for (thing, base) in [
        (sso, postgres),
        (cloud, postgres),
        (tickets, postgres),
        (paper, postgres),
        (grafana, postgres),
        (invoices, maria),
        (handbook, maria),
        (gear, maria),
        (sso, redis),
        (cloud, redis),
        (tickets, redis),
        (paper, redis),
    ] {
        m.need(thing, &[base], if base == redis { "Quick memory" } else { "Database" });
    }
    for thing in [cloud, invoices, handbook, vault, tickets, gear, paper, sso] {
        m.need(thing, &[traefik], "Web address");
    }
    for thing in [cloud, handbook, tickets, gear, paper] {
        m.need(thing, &[sso], "Sign-in");
    }
    m.need(cloud, &[nfs], "Its files");
    m.need(paper, &[nfs], "Its files");
    m.need(cameras, &[camera], "The picture");
    m.need(loki, &[s3], "Its logs");
    m.need(traefik, &[dns1, dns2], "Names");
    m.need(alerts, &[ntfy], "A way to tell somebody");
    m.need(alerts, &[prom], "Figures");
    m.need(grafana, &[prom], "Figures");
    m.need(print, &[printer], "The printer");
    m.need(phones, &[trunk], "The phone line");
    m.need(office, &[traefik], "Web address");

    m.people("Reception", 2, &[phones, doors, print]);
    m.people("Accounts", 4, &[invoices, shares, mail, print]);
    m.people("Sales", 9, &[mail, teams, cloud, phones]);
    m.people("Workshop", 8, &[shares, handbook, tickets]);
    m.people("Design", 5, &[shares, cloud, teams]);
    m.people("Away", 2, &[vpn, teams]);

    m.note(ad1, data("C:\\Windows\\NTDS"));
    m.note(ad2, data("C:\\Windows\\NTDS"));
    m.note(
        postgres,
        Words {
            data: "/var/lib/postgresql",
            backup: "Machine backups, 01:00",
            restart: "systemctl restart postgresql, then Nextcloud, Help desk and Paperless.",
            text: "Version 17. Read the release notes before the next step up.",
        },
    );
    m.note(maria, data("/var/lib/mysql"));
    m.note(
        shares,
        Words {
            data: "tank/shares, 3.1 TB",
            backup: "File backups, 02:00, and Copies elsewhere",
            restart: "Services, SMB, off and on.",
            text: "",
        },
    );
    m.note(
        cloud,
        Words {
            data: "tank/nextcloud, 1.4 TB",
            backup: "File backups, 02:00, and Copies elsewhere",
            restart: "On apps-1: docker compose restart nextcloud. Wait two minutes for the first page.",
            text: "Everyone signs in with their Windows account. New people get 20 GB.",
        },
    );
    m.note(invoices, data("MariaDB, invoices"));
    m.note(handbook, data("MariaDB, handbook"));
    m.note(tickets, data("PostgreSQL, helpdesk"));
    m.note(paper, data("tank/paper, 90 GB"));
    m.note(vault, data("/srv/vaultwarden"));
    m.note(gear, data("MariaDB, gear"));
    m.note(phones, data("/var/lib/3cxpbx"));
    m.note(doors, data("D:\\Doors"));
    m.note(cameras, data("E:\\Video, 30 days"));
    m.note(prom, data("/srv/prometheus, 90 days"));
    m.note(s3, data("tank/objects"));
    m.note(site, data("At the web host"));
    m.people("IT", 2, &[kuma, grafana, unifi]);
    m.kept("IT", (pbs, "Every night at 01:00"), &[vault, cameras, site, doors, scrub, office, crowd]);
    drawn(m.m.d)
}

/// The house, with what runs on its server and its storage.
pub fn home() -> Document {
    let mut m = Writing::new(samples::home());
    let router = m.machine("Router", "openwrt", "192.168.0.1");
    m.run(router, "wireguard", "Way in", 51820);
    m.machine("Switch", "", "192.168.0.2");
    let nas = m.machine("NAS", "truenas", "192.168.0.10");
    m.run(nas, "samba", "Shared folders", 445);
    let nfs = m.run(nas, "nfs-server", "Films and photos", 2049);
    m.run(nas, "syncthing", "Phones in step", 8384);
    let server = m.machine("Home server", "linux-server", "192.168.0.11");
    let docker = m.host(server, "docker", "Docker", "");
    m.run(docker, "pi-hole", "DNS", 53);
    let films = m.run(docker, "jellyfin", "Films", 8096);
    let photos = m.run(docker, "immich", "Photos", 2283);
    let base = m.run(docker, "postgresql", "PostgreSQL", 5432);
    let lights = m.run(docker, "home-assistant", "Lights", 8123);
    let zigbee = m.run(docker, "zigbee2mqtt", "Zigbee", 8080);
    let mqtt = m.run(docker, "mosquitto", "Messages", 1883);
    let books = m.run(docker, "audiobookshelf", "Audiobooks", 13378);
    let vault = m.run(docker, "vaultwarden", "Passwords", 8081);
    let food = m.run(docker, "mealie", "Recipes", 9925);
    let proxy = m.run(docker, "caddy", "Web addresses", 443);
    let backups = m.run(docker, "restic", "Backups", 0);
    let away = m.cloud("Elsewhere");
    let copies = m.run(away, "backblaze-b2", "Copies", 0);
    let calls = m.run(away, "zoom", "Video calls", 0);
    m.need(films, &[nfs], "The films");
    m.need(photos, &[nfs], "The photos");
    m.need(photos, &[base], "Database");
    m.need(lights, &[mqtt], "Messages");
    m.need(zigbee, &[mqtt], "Messages");
    m.need(lights, &[zigbee], "The lamps");
    m.need(books, &[nfs], "The books");
    m.need(vault, &[proxy], "Web address");
    m.need(food, &[proxy], "Web address");
    m.need(backups, &[copies], "Somewhere to put them");
    for (name, at) in [("Sam", "TV"), ("Otto", "Tablet"), ("Ada", "Study PC"), ("Kit", "Laptop")] {
        m.seats.push((name, at));
    }
    m.people("Sam", 1, &[films]);
    m.people("Otto", 1, &[lights]);
    m.people("Ada", 1, &[photos]);
    m.people("Kit", 1, &[calls]);
    m.note(photos, data("tank/photos, 640 GB"));
    m.note(lights, data("/srv/home-assistant"));
    m.note(vault, data("/srv/vaultwarden"));
    m.kept("Ada", (backups, "Every night at 03:00"), &[food]);
    drawn(m.m.d)
}

/// The office with its machines, and nothing on them yet.
pub fn bare() -> Document {
    let mut document = office();
    document.services.retain(|_| false);
    document.people.retain(|_| false);
    let clouds = document.devices.iter().filter(|d| d.device_type == DeviceType::Cloud);
    let clouds = clouds.map(|d| d.id.clone()).collect();
    document.remove_devices(&clouds);
    document
}

/// Several floors of machines with hundreds of services on them, to see how it holds.
pub fn large(machines: usize, services: usize) -> Document {
    let mut m = Writing { m: Making::new("Harbour House"), made: Vec::new(), seats: Vec::new() };
    let halls = ["Hall A", "Hall B", "Branch north", "Branch south"];
    let words = ["esx-a", "esx-b", "north-", "south-"];
    let places: Vec<Id> = halls.iter().map(|name| m.m.room(name)).collect();
    let kinds: Vec<_> = all()
        .iter()
        .filter(|k| {
            !["machines-virtual", "containers", "games", "media", "home"].contains(&k.group.slug())
                && !k.runs.contains(&nexmap_services::How::Cloud)
        })
        .collect();
    for (hall, place) in places.iter().enumerate() {
        let name = format!("UPS {}", hall + 1);
        m.m.add(DeviceType::Ups, None, &name, place, 0.);
        m.m.add(DeviceType::Switch, None, &format!("Switch {}", hall + 1), place, 40.);
        if hall > 0 {
            m.m.link(("Switch 1", None), &format!("Switch {}", hall + 1), "Fibre");
        }
    }
    let hosts = machines.clamp(1, 24);
    let (mut bases, mut signs, mut turn, mut count): (Vec<usize>, Vec<usize>, usize, usize) =
        (Vec::new(), Vec::new(), 0, 0);
    let mut last = Vec::new();
    for number in 0..machines {
        let hall = (number * 7 / 5) % 4;
        let switch = format!("Switch {}", hall + 1);
        if number >= hosts {
            let kinds =
                [DeviceType::EndUser, DeviceType::Printer, DeviceType::IpPhone, DeviceType::AccessPoint];
            let name = format!("{}{number:03}", ["desk-", "print-", "phone-", "wifi-"][number % 4]);
            m.m.add(kinds[number % 4].clone(), None, &name, &places[hall], 30.);
            m.m.link((&switch, None), &name, "Ethernet");
            continue;
        }
        let name = format!("{}{:02}", words[hall], number + 1);
        m.m.add(DeviceType::Server, None, &name, &places[hall], 300.);
        m.m.plug(&name, &format!("UPS {}", hall + 1));
        m.m.link((&switch, None), &name, "Ethernet");
        let host = m.machine(&name, "proxmox-ve", &format!("10.{}.0.{}", 40 + hall, 11 + number));
        let own = services * (number + 1) / hosts - services * number / hosts;
        let mut left = own.saturating_sub(5);
        for guest in 0..5 {
            let address = format!("10.{}.{}.{}", 40 + hall, 1 + number, 50 + guest);
            let vm = m.host(host, "linux-server", &format!("{name}-vm{}", guest + 1), &address);
            let here = if guest == 4 { left } else { (own / 5 + guest).min(left) };
            left -= here;
            for _ in 0..here {
                turn = (turn + 37) % kinds.len().max(1);
                let Some(kind) = kinds.get(turn) else { continue };
                let made = m.run(vm, kind.slug, kind.name, 8000 + turn as u16);
                count += 1;
                last.push(made);
                match kind.group {
                    nexmap_services::Group::Databases => bases.push(made),
                    nexmap_services::Group::Identity => signs.push(made),
                    _ => {
                        let base = bases.iter().rev().nth(turn % 5).copied();
                        if let Some(base) = base {
                            m.need(made, &[base], "Database");
                        }
                        if let Some(sign) =
                            signs.iter().rev().nth(turn % 3).filter(|_| turn % 4 == 0).copied()
                        {
                            m.need(made, &[sign], "Accounts and sign-in");
                        }
                    }
                }
            }
        }
    }
    let some = |from: usize, step: usize| -> Vec<usize> {
        last.iter().rev().skip(from).step_by(step.max(1)).take(3).copied().collect()
    };
    m.people("Everybody", 420, &some(3, count / 9));
    m.people("Service desk", 14, &some(20, count / 7));
    m.m.d
}

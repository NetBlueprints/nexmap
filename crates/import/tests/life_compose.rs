//! Compose files as people have them: several files, anchors, extends, a VPN that others hang on.

#![allow(clippy::unwrap_used)]

use std::{collections::HashSet, time::Instant};

use nexmap_import::{Compose, looks_like_compose, read_compose};
use nexmap_model::*;

fn host() -> (Document, Target) {
    let mut doc = Document::new("Compose");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let own = Device { name: "dock".into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    let on = Target::device(own.id.clone());
    doc.devices.insert(own);
    (doc, on)
}

fn all(c: &Compose) -> HashSet<usize> {
    (0..c.services.len()).collect()
}

fn say(doc: &Document) {
    let name = |t: &Target| match (t.service_id(), t.device_id()) {
        (Some(s), _) => doc.services.get(s.as_str()).map_or("gone".into(), |s| s.name.clone()),
        (_, Some(d)) => doc.devices.get(d.as_str()).map_or("gone".into(), |s| s.name.clone()),
        _ => "internet".into(),
    };
    for s in doc.services.iter() {
        println!(
            "      {} [{}] on {:?} needs {:?} ports {:?} image {:?}",
            s.name,
            s.kind.clone().unwrap_or_default(),
            s.runs_on.iter().map(name).collect::<Vec<_>>(),
            s.needs
                .iter()
                .map(|n| (n.any_of.iter().map(name).collect::<Vec<_>>(), n.role.clone()))
                .collect::<Vec<_>>(),
            s.ports.iter().map(|p| (p.port, p.to, p.inside, p.name.clone())).collect::<Vec<_>>(),
            s.image
        );
    }
}

#[test]
#[ignore = "prints"]
fn files_as_people_have_them() {
    let files: &[(&str, &[&str])] = &[
        (
            "two files, each with a db of its own",
            &[
                "name: shop\nservices:\n  web:\n    image: nginx\n    depends_on: [db]\n  db:\n    image: postgres:16\n",
                "name: wiki\nservices:\n  wiki:\n    image: requarks/wiki\n    depends_on: [db]\n  db:\n    image: mariadb:11\n",
            ],
        ),
        (
            "two files, each with a Postgres called db",
            &[
                "name: shop\nservices:\n  web:\n    image: nginx\n    depends_on: [db]\n  db:\n    image: postgres:16\n    container_name: shop-db\n    volumes: ['shop-data:/var/lib/postgresql/data']\n",
                "name: wiki\nservices:\n  wiki:\n    image: requarks/wiki\n    depends_on: [db]\n  db:\n    image: postgres:14\n    container_name: wiki-db\n    volumes: ['wiki-data:/var/lib/postgresql/data']\n",
            ],
        ),
        (
            "the same without names of containers",
            &[
                "name: shop\nservices:\n  web: { image: nginx, depends_on: [db] }\n  db: { image: 'postgres:16' }\n",
                "name: wiki\nservices:\n  wiki: { image: requarks/wiki, depends_on: [db] }\n  db: { image: 'postgres:14' }\n",
            ],
        ),
        (
            "a file and its override",
            &[
                "services:\n  web:\n    image: nginx\n    ports: ['80:80']\n",
                "services:\n  web:\n    ports: ['8080:80']\n    depends_on: [cache]\n  cache:\n    image: redis\n",
            ],
        ),
        (
            "through a VPN",
            &[
                "services:\n  vpn:\n    image: qmcgaw/gluetun\n    ports: ['8081:8081']\n  torrent:\n    image: linuxserver/qbittorrent\n    network_mode: service:vpn\n  spy:\n    image: busybox\n    network_mode: 'container:torrent'\n",
            ],
        ),
        (
            "links, volumes_from, extends, include",
            &[
                "include: [other.yml]\nservices:\n  base:\n    image: alpine\n  a:\n    extends: { service: base }\n    links: ['b:database']\n    volumes_from: ['c:ro']\n  b: { image: mysql }\n  c: { image: busybox }\n",
            ],
        ),
        (
            "anchors that merge a list of maps",
            &[
                "x-a: &a { restart: always, depends_on: [db] }\nx-b: &b { image: 'nextcloud:30' }\nservices:\n  one:\n    <<: [*a, *b]\n  two: { <<: *a, image: nginx }\n  db: { image: postgres }\n",
            ],
        ),
        (
            "in a circle and on itself",
            &[
                "services:\n  a: { image: nginx, depends_on: [b] }\n  b: { image: redis, depends_on: [a, b] }\n",
            ],
        ),
        (
            "no services",
            &[
                "services: {}\n",
                "services:\n",
                "services: []\n",
                "networks: { back: {} }\n",
                "",
                "services:\n  web:\n",
            ],
        ),
        (
            "replicas, profiles, build only",
            &[
                "services:\n  web: { build: ., deploy: { replicas: 3 }, profiles: [debug] }\n  job: { build: { context: ./job } }\n",
            ],
        ),
        ("two documents", &["services:\n  a: { image: nginx }\n---\nservices:\n  b: { image: redis }\n"]),
        ("as JSON", &["{\"services\": {\"web\": {\"image\": \"nginx\", \"ports\": [\"80:80\"]}}}"]),
        (
            "with a mark at the start and Windows lines",
            &["\u{feff}services:\r\n  web:\r\n    image: nginx\r\n"],
        ),
        ("tabs", &["services:\n\tweb:\n\t\timage: nginx\n"]),
        ("the same name twice", &["services:\n  web: { image: nginx }\n  web: { image: redis }\n"]),
        (
            "odd names and ports",
            &[
                "services:\n  'متجر': { image: nginx, ports: ['99999:80', '80', '0:0', '10-5:10-5', '1-65535:1-65535'] }\n  '': { image: redis }\n  12: { image: redis }\n  null: { image: redis }\n",
            ],
        ),
    ];
    for (what, files) in files {
        println!("== {what}");
        let (mut doc, on) = host();
        for text in *files {
            match read_compose(text.as_bytes()) {
                Ok(c) => {
                    let made = c.apply(&mut doc, &all(&c), Some(&on));
                    println!(
                        "   {} found, {} added, looks like one: {}",
                        c.services.len(),
                        made.len(),
                        looks_like_compose(text)
                    );
                    c.left_out.iter().for_each(|l| println!("   says: {l}"));
                    let count = doc.services.len();
                    c.apply(&mut doc, &all(&c), Some(&on));
                    if doc.services.len() != count {
                        println!("   DOUBLED when read again");
                    }
                }
                Err(e) => println!("   refused: {e}"),
            }
        }
        say(&doc);
    }
}

#[test]
#[ignore = "prints how long it takes"]
fn very_large_files() {
    for n in [100, 1000, 5000, 20000] {
        let mut text = "x-c: &c { restart: always, networks: [back] }\nservices:\n".to_owned();
        for i in 0..n {
            text += &format!(
                "  s{i}:\n    <<: *c\n    image: nginx:{i}\n    ports: ['{}:80']\n    depends_on: [s{}]\n    volumes: ['/mnt/nas/films{i}:/f']\n",
                1000 + i % 60000,
                (i + 1) % n
            );
        }
        let t = Instant::now();
        match read_compose(text.as_bytes()) {
            Ok(c) => {
                let read = t.elapsed();
                let (mut doc, on) = host();
                let t = Instant::now();
                let made = c.apply(&mut doc, &all(&c), Some(&on));
                println!(
                    "{n} services, {} KB: read {read:.0?}, {} found, {} added in {:.0?}",
                    text.len() / 1024,
                    c.services.len(),
                    made.len(),
                    t.elapsed()
                );
            }
            Err(e) => println!("{n} services, {} KB: refused in {:.0?}: {e}", text.len() / 1024, t.elapsed()),
        }
    }
}

/// Two stacks on one machine, each with a database of its own, as nearly everybody has them.
#[test]
#[ignore = "the second database is taken for the first"]
fn two_stacks_keep_their_own_databases() {
    let (mut doc, on) = host();
    for text in [
        "name: shop\nservices:\n  web:\n    image: nginx\n    depends_on: [db]\n  db:\n    image: postgres:16\n",
        "name: wiki\nservices:\n  wiki:\n    image: requarks/wiki\n    depends_on: [db]\n  db:\n    image: postgres:14\n",
    ] {
        let compose = read_compose(text.as_bytes()).unwrap();
        compose.apply(&mut doc, &all(&compose), Some(&on));
    }
    assert_eq!(doc.services.iter().filter(|s| s.name.starts_with("db")).count(), 2);
}

/// The same proxy on two servers.
#[test]
#[ignore = "the one on the second server is taken for the first and is not added"]
fn two_servers_each_have_their_own() {
    let (mut doc, on) = host();
    let layer = doc.layers.at(0).unwrap().id.clone();
    let second = Device { name: "dock2".into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    let two = Target::device(second.id.clone());
    doc.devices.insert(second);
    let proxy = "services:\n  traefik:\n    image: traefik:v3\n";
    let both = "services:\n  traefik:\n    image: traefik:v3\n  shop:\n    image: nginx\n    depends_on: [traefik]\n";
    for (text, on) in [(proxy, &on), (both, &two)] {
        let compose = read_compose(text.as_bytes()).unwrap();
        compose.apply(&mut doc, &all(&compose), Some(on));
    }
    say(&doc);
    assert_eq!(doc.services.iter().filter(|s| s.name == "traefik").count(), 2);
}

//! Docker Compose files, honest and hostile.

#![allow(clippy::unwrap_used)]

use std::{collections::HashSet, time::Instant};

use nexmap_import::{Compose, ImportError, There, looks_like_compose, read_compose};
use nexmap_model::*;

/// Everything here is invented.
const SHOP: &str = r##"
name: ${PROJECT:-shop}
x-common: &common
  restart: unless-stopped
  networks: [back]
  environment: &env
    DB_PASSWORD: hunter2-common
services:
  web:
    <<: *common
    image: registry.example.net:5000/shop/web:${TAG:-3.1}
    container_name: shop-web
    ports:
      - "8080:80"
      - "127.0.0.1:${ADMIN_PORT:-9000}:9000"
      - "[::1]:9443:443"
      - "7000-7010:7000-7010/udp"
      - "${UNKNOWN}:81"
      - "3000"
    depends_on:
      db: { condition: service_healthy }
      cache: { condition: service_started, required: false }
      gone: {}
    environment:
      - DATABASE_URL=postgres://shop:hunter2-url@db/shop
    env_file: hunter2.env
    command: ["serve", "--key", "hunter2-command"]
    labels: { "admin.token": "hunter2-label" }
    volumes:
      - ./config:/config:ro
      - uploads:/srv/uploads
      - 'C:\data:/data'
      - //shop:hunter2-share@nas/files:/files
      - /var/run/docker.sock:/var/run/docker.sock
      - { type: bind, source: /srv/logs, target: /logs }
      - { type: tmpfs, target: /tmp }
  db:
    <<: *common
    image: postgres:16-alpine@sha256:00ff
    expose: ["5432"]
    healthcheck: { test: "pg_isready -P hunter2-check" }
    networks: { back: { aliases: [database] } }
  cache:
    image: "valkey/valkey:${VERSION}"
    environment: *env
    secrets: [hunter2-secret]
  hidden:
    image: https://user:hunter2-image@registry.example.net/x
    network_mode: "service:web"
    ports:
      - target: 5353
        published: "15353"
        protocol: udp
volumes:
  uploads: { driver_opts: { o: "username=x,password=hunter2-volume" } }
secrets:
  hunter2-secret: { file: ./hunter2.txt }
"##;

fn all(compose: &Compose) -> HashSet<usize> {
    (0..compose.services.len()).collect()
}

#[test]
fn a_file_is_read_as_it_is_meant() {
    let compose = read_compose(SHOP.as_bytes()).unwrap();
    assert_eq!(compose.name.as_deref(), Some("shop"));
    let [web, db, cache, hidden] = &compose.services[..] else { panic!("{:?}", compose.services.len()) };
    assert_eq!(
        (web.image.as_deref(), web.version.as_deref()),
        (Some("registry.example.net:5000/shop/web"), Some("3.1"))
    );
    assert_eq!((web.kind, db.kind.unwrap().slug, cache.kind.unwrap().slug), (None, "postgresql", "valkey"));
    let ports: Vec<_> = web.ports.iter().map(|p| (p.outside, p.inside, p.protocol.as_str())).collect();
    assert_eq!(
        ports,
        [
            (Some((8080, 8080)), Some(80), "tcp"),
            (Some((9000, 9000)), Some(9000), "tcp"),
            (Some((9443, 9443)), Some(443), "tcp"),
            (Some((7000, 7010)), Some(7000), "udp"),
            (None, Some(3000), "tcp"),
        ]
    );
    assert_eq!(web.needs.iter().map(|n| (n.on, n.optional)).collect::<Vec<_>>(), [(1, false), (2, true)]);
    assert_eq!(
        web.folders,
        ["./config → /config", "uploads → /srv/uploads", "C:\\data → /data", "/srv/logs → /logs"]
    );
    assert_eq!(
        (web.networks.clone(), db.networks.clone()),
        (vec!["back".to_owned()], vec!["back".to_owned()])
    );
    assert_eq!((db.version.as_deref(), db.ports[0].inside), (Some("16-alpine"), Some(5432)));
    assert_eq!((hidden.image.as_deref(), hidden.needs[0].on), (None, 0));
    assert_eq!(hidden.ports[0].outside, Some((15353, 15353)));
    let told = compose.left_out.join("\n");
    assert!(told.contains("web waits for gone") && told.contains("A port of web"), "{told}");
}

#[test]
fn nothing_secret_is_kept_or_shown() {
    let compose = read_compose(SHOP.as_bytes()).unwrap();
    assert!(!format!("{compose:?}").contains("hunter2"));
    let mut doc = Document::new("Shop");
    let _ = compose.apply(&mut doc, &all(&compose), None);
    assert!(!to_json(&doc).unwrap().contains("hunter2"));
}

#[test]
fn it_becomes_services_that_hang_together() {
    let compose = read_compose(SHOP.as_bytes()).unwrap();
    let mut doc = Document::new("Shop");
    let docker = Service { kind: Some("docker".into()), ..Service::new("Docker") };
    let on = Target::service(docker.id.clone());
    doc.services.insert(docker);
    let mut editor = Editor::new(doc);
    let chosen = HashSet::from([0, 1]);
    editor.edit("Import", |d| drop(compose.apply(d, &chosen, Some(&on))));
    let doc = editor.document();
    let (web, db) = (doc.services.at(1).unwrap(), doc.services.at(2).unwrap());
    assert_eq!((web.name.as_str(), &web.runs_on), ("web", &vec![on]));
    assert_eq!(web.needs[0].any_of, [Target::service(db.id.clone())]);
    // The cache was not chosen, so its place is open, and it says what goes there.
    assert_eq!((web.needs[1].any_of.len(), web.needs[1].role.as_deref()), (0, Some("valkey")));
    assert_eq!((web.ports[0].port, web.ports[0].inside), (Some(8080), Some(80)));
    assert_eq!((web.ports[1].port, web.ports[1].inside), (Some(9000), None));
    assert_eq!((db.kind.as_deref(), db.suggested.as_slice()), (Some("postgresql"), &["kind".to_owned()][..]));
    let loaded = load(to_json(doc).unwrap().as_bytes()).unwrap();
    assert_eq!((loaded.repairs.len(), &loaded.document), (0, doc));
}

#[test]
fn what_is_no_compose_file_says_why() {
    let error = |text: &str| read_compose(text.as_bytes()).unwrap_err();
    assert_eq!(error("  \n"), ImportError::Empty);
    assert_eq!(error("just words"), ImportError::NoServices);
    assert_eq!(error("services:\n"), ImportError::NoServices);
    assert_eq!(error("services: 7"), ImportError::NoServices);
    assert_eq!(error("- a\n- b\n"), ImportError::NoServices);
    assert!(matches!(error("services:\n  a: [1\n  b: }"), ImportError::BadYaml { .. }));
    assert!(looks_like_compose(SHOP) && !looks_like_compose("our services: many"));
    // Of what makes no sense, the rest is still read, but for what has no name.
    let odd = "services:\n  a: 7\n  b: [x]\n  c: {image: [1], ports: {a: b}, depends_on: 5, volumes: x}\n  ? {q: r}\n  : 1\n";
    assert_eq!(read_compose(odd.as_bytes()).unwrap().services.len(), 3);
}

#[test]
fn hostile_files_end_quickly() {
    let from = Instant::now();
    // Each line holds the one before it ten times over.
    let mut bomb = String::from("a0: &a0 [x, x]\n");
    for n in 1..60 {
        let last = n - 1;
        bomb += &format!("a{n}: &a{n} [{}]\n", vec![format!("*a{last}"); 10].join(", "));
    }
    bomb += "services:\n  web: {ports: *a59, volumes: *a59, networks: *a59, depends_on: *a59}\n";
    assert_eq!(read_compose(bomb.as_bytes()).unwrap().services.len(), 1);
    // The same with maps that take each other in.
    let mut merged = String::from("m0: &m0 {image: redis}\n");
    for n in 1..60 {
        let last = n - 1;
        merged += &format!("m{n}: &m{n} {{<<: [{}]}}\n", vec![format!("*m{last}"); 10].join(", "));
    }
    merged += "services:\n  web: {<<: *m59}\n";
    assert_eq!(read_compose(merged.as_bytes()).unwrap().services[0].kind.unwrap().slug, "redis");
    for hostile in [
        "[".repeat(100_000),
        "a: ".repeat(50_000),
        "- ".repeat(100_000),
        format!("services: {}", "{a: ".repeat(1000)),
        "&a [*a, *a]".into(),
        "services: &s {a: *s, <<: *s}".into(),
        "services:\n  a:\n    ports: [\"99999:1\", \"-1\", \"1-\", \"5-2\", \"::::\", \"/\", \"]\", \"${\", \"$\", \"${-\"]".into(),
        "services:\n".to_owned() + &(0..3000).map(|n| format!("  s{n}: {{}}\n")).collect::<String>(),
        "\u{0}services:\n  a: {}".into(),
        "services:\n  a: !!binary |\n   ////\n".into(),
        "%YAML 9.9\n---\nservices: {a: {}}".into(),
    ] {
        let _ = read_compose(hostile.as_bytes());
    }
    assert_eq!(
        read_compose(&vec![b'a'; 3 * 1024 * 1024]).unwrap_err(),
        ImportError::ComposeTooLarge { megabytes: 3 }
    );
    let many: String = (0..150_000).map(|n| format!("- {n}\n")).collect();
    let _ = read_compose(many.as_bytes());
    assert!(from.elapsed().as_secs() < 20, "{:?}", from.elapsed());
}

#[test]
fn no_damage_makes_it_panic() {
    let mut dice = 0x2545_f491_4f6c_dd1du64;
    let mut roll = |sides: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % sides as u64) as usize
    };
    for _ in 0..3000 {
        let mut bytes = SHOP.as_bytes().to_vec();
        for _ in 0..=roll(6) {
            let at = roll(bytes.len());
            match roll(4) {
                0 => bytes[at] = roll(256) as u8,
                1 => drop(bytes.remove(at)),
                2 => bytes.insert(at, b"{}[]&*:-\"'\n $<"[roll(14)]),
                _ => bytes.truncate(at.max(1)),
            }
        }
        if let Ok(compose) = read_compose(&bytes) {
            let mut doc = Document::new("Any");
            let _ = compose.apply(&mut doc, &all(&compose), None);
            assert!(to_json(&doc).is_ok());
        }
    }
}

/// A stack as somebody has it, with folders on a file server.
const STACK: &str = include_str!("first/stack.yml");

fn device(kind: DeviceType, name: &str, address: &str, doc: &mut Document) -> Id {
    let layer = doc.layers.at(0).unwrap().id.clone();
    let own =
        Device { name: name.into(), management_ip: Some(address.into()), ..Device::new(kind, 0., 0., layer) };
    let id = own.id.clone();
    doc.devices.insert(own);
    id
}

fn share(name: &str, on: &Id, doc: &mut Document) -> Id {
    let own = Service { runs_on: vec![Target::device(on.clone())], ..Service::new(name) };
    let id = own.id.clone();
    doc.services.insert(own);
    id
}

fn needs(doc: &Document, name: &str) -> Vec<String> {
    let own = doc.services.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"));
    let word = |t: &Target| match (t.service_id(), t.device_id()) {
        (Some(s), _) => doc.services.get(s.as_str()).unwrap().name.clone(),
        (_, Some(d)) => doc.devices.get(d.as_str()).unwrap().name.clone(),
        _ => "internet".into(),
    };
    own.needs
        .iter()
        .map(|n| n.any_of.first().map_or_else(|| n.notes.clone().unwrap_or_default(), word))
        .collect()
}

#[test]
fn folders_on_a_file_server_are_needs() {
    let compose = read_compose(STACK.as_bytes()).unwrap();
    assert_eq!(compose.services.len(), 16);
    assert!(compose.names_machine("dock") && !compose.names_machine("atlas"));
    // The server is there, with one of its shares.
    let mut doc = Document::new("Lab");
    let vault = device(DeviceType::Nas, "vault", "192.168.30.20/24", &mut doc);
    share("media", &vault, &mut doc);
    assert!(compose.far_missing(&doc).is_empty());
    drop(compose.apply(&mut doc, &all(&compose), None));
    assert_eq!(needs(&doc, "jellyfin"), ["media"]);
    assert_eq!(needs(&doc, "sonarr"), ["prowlarr", "qbit", "media"]);
    assert_eq!(needs(&doc, "immich"), ["postgres", "redis", "vault"]);
    assert_eq!(needs(&doc, "vaultwarden"), [""; 0]);
}

/// Films are under `/mnt/nas`, and nothing in the file says what that is.
#[test]
fn a_folder_under_a_mount_is_asked_about_and_a_need_once_somebody_says_so() {
    let text = "services:\n  jellyfin:\n    image: jellyfin/jellyfin\n    volumes: ['/srv/jelly:/config', '/mnt/nas/films:/films', '/mnt/nas/music:/music']\n  sonarr:\n    image: x\n    volumes: ['/mnt/nas/films/new:/films']\n  plain:\n    image: x\n    volumes: ['/srv/own:/own', 'mnt:/mnt/nas']\n";
    let compose = read_compose(text.as_bytes()).unwrap();
    let every = |_: usize| true;
    let mut doc = Document::new("Lab");
    let dock = device(DeviceType::Server, "dock", "192.0.2.10", &mut doc);
    assert!(compose.mounted(&doc, &every, None).is_empty(), "there is nothing it could be on");
    let vault = device(DeviceType::Nas, "vault", "192.0.2.20", &mut doc);
    share("films", &vault, &mut doc);
    let asked = compose.mounted(&doc, &every, Some(&dock));
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0].place.as_str(), &asked[0].device), ("/mnt/nas", &vault));
    assert_eq!(asked[0].used.iter().map(|u| u.0).collect::<Vec<_>>(), [0, 1]);
    // Of one folder the whole way is named.
    assert_eq!(compose.mounted(&doc, &|i| i == 1, None)[0].place, "/mnt/nas/films/new");
    // On the file server itself, that is a disk of its own.
    assert!(compose.mounted(&doc, &every, Some(&vault)).is_empty());

    // Nobody has said so.
    let on = Target::device(dock);
    let mut silent = doc.clone();
    compose.apply(&mut silent, &all(&compose), Some(&on));
    assert_eq!(needs(&silent, "jellyfin"), [""; 0]);
    // Somebody has. The share that is there is taken, and the device for what has none.
    let mut said = doc.clone();
    compose.apply_with(&mut said, &all(&compose), Some(&on), &asked);
    assert_eq!(needs(&said, "jellyfin"), ["films", "vault"]);
    assert_eq!((needs(&said, "sonarr"), needs(&said, "plain")), (vec!["films".to_owned()], vec![]));
    // Said later of what is there already, and only once.
    for _ in 0..2 {
        compose.apply_with(&mut silent, &HashSet::new(), Some(&on), &asked);
        assert_eq!(needs(&silent, "jellyfin"), ["films", "vault"]);
    }

    // With two file servers only the one of that name is asked about.
    let nas = device(DeviceType::Nas, "NAS", "192.0.2.21", &mut doc);
    assert_eq!(compose.mounted(&doc, &every, None)[0].device, nas);
    doc.devices.remove(nas.as_str());
    device(DeviceType::Nas, "attic", "192.0.2.22", &mut doc);
    assert!(compose.mounted(&doc, &every, None).is_empty());
}

#[test]
fn a_server_that_is_missing_is_said_and_joined_when_it_comes() {
    let compose = read_compose(STACK.as_bytes()).unwrap();
    let doc = Document::new("Lab");
    assert_eq!(compose.far_missing(&doc), [("192.168.30.20".to_owned(), 6)]);
    let mut editor = Editor::new(doc);
    editor.edit("Import", |d| drop(compose.apply(d, &all(&compose), None)));
    let missing = editor.document().far_missing();
    assert_eq!((missing.len(), missing[0].1.len()), (1, 6));
    assert_eq!(needs(editor.document(), "jellyfin"), ["Folders on 192.168.30.20: media"]);
    // Whichever way it is added, all six hang on it.
    editor.edit("Add", |d| {
        let vault = device(DeviceType::Nas, "vault", "192.168.30.20", d);
        share("photos", &vault, d);
    });
    let doc = editor.document();
    assert!(doc.far_missing().is_empty());
    assert_eq!(
        (needs(doc, "jellyfin"), needs(doc, "immich")),
        (vec!["vault".into()], vec!["postgres".into(), "redis".into(), "photos".into()])
    );
}

#[test]
fn every_way_to_write_a_folder_elsewhere_is_known() {
    let text = "services:\n  a:\n    image: x\n    volumes: ['//nas1/films:/films']\n  b:\n    image: x\n    volumes:\n      - type: bind\n        source: //robin:hunter2@nas2/files/box\n        target: /box\n  c:\n    image: x\n    volumes: ['share:/x', '/mnt/films/old:/old', '/srv/own:/own']\n  d:\n    image: x\n    volumes: [far:/x]\nvolumes:\n  share: { driver_opts: { type: cifs, device: '//192.0.2.9/share', o: 'username=x,password=hunter2,addr=192.0.2.9' } }\n  far: { driver_opts: { type: nfs, device: 'nas3:/data/far', o: 'rw' } }\n  films: { driver_opts: { type: nfs, device: ':/mnt/films', o: 'addr=192.0.2.7,nolock' } }\n";
    let compose = read_compose(text.as_bytes()).unwrap();
    let far: Vec<Vec<(&str, &str)>> = compose
        .services
        .iter()
        .map(|s| s.far.iter().map(|f| (f.host.as_str(), f.share.as_str())).collect())
        .collect();
    assert_eq!(
        far,
        [
            vec![("nas1", "films")],
            vec![("nas2", "box")],
            vec![("192.0.2.9", "share"), ("192.0.2.7", "old")],
            vec![("nas3", "far")]
        ]
    );
    assert!(!format!("{compose:?}").contains("hunter2"));
}

#[test]
fn the_same_file_again_doubles_nothing() {
    let compose = read_compose(STACK.as_bytes()).unwrap();
    let mut doc = Document::new("Lab");
    assert_eq!(compose.apply(&mut doc, &all(&compose), None).len(), 16);
    let first = doc.clone();
    assert_eq!(compose.there(&doc, None).iter().filter(|t| matches!(t, There::Same(_))).count(), 16);
    assert!(compose.apply(&mut doc, &all(&compose), None).is_empty());
    assert!(doc == first);
}

/// As it comes out of a chat, a mail or a terminal.
#[test]
fn a_file_that_is_not_whole_is_still_one() {
    let part = STACK.split("services:\n").nth(1).unwrap().split("\nvolumes:").next().unwrap();
    let flat: String = STACK.lines().map(|l| format!("{}\n", l.trim_start())).collect();
    let odd: String = STACK
        .lines()
        .enumerate()
        .map(|(n, l)| format!("{}{l}\n", if n % 7 == 3 { " " } else { "" }))
        .collect();
    let quoted: String = STACK.lines().map(|l| format!("    {l}\n")).collect();
    for (way, text) in [
        ("words before it", format!("here is my stack, hope it helps\n\n{STACK}")),
        ("a part", part.to_owned()),
        ("one block", "  jellyfin:\n    image: jellyfin/jellyfin\n    ports: [\"8096:8096\"]\n".into()),
        ("no spaces", flat),
        ("odd spaces", odd),
        ("all further in", quoted),
    ] {
        assert!(looks_like_compose(&text), "{way}");
        let compose = read_compose(text.as_bytes()).unwrap_or_else(|e| panic!("{way}: {e}"));
        assert!(
            compose.services.iter().any(|s| s.name == "jellyfin" && !s.ports.is_empty()),
            "{way}: {compose:?}"
        );
        assert!(way == "one block" || compose.services.len() == 16, "{way}: {}", compose.services.len());
        assert!(!format!("{compose:?}").contains("hunter2"), "{way}");
    }
    for text in [
        "services:\n  - DNS\n",
        "image: a picture of the cat",
        "HOME 20 10.0.0.0/24\ncore: switch\n  den: server",
        "Ports: 24\nVolumes: 3",
    ] {
        assert!(!looks_like_compose(text), "{text}");
    }
}

/// Written by hand, in a hurry, and with everything in the wrong place.
#[test]
fn no_odd_way_to_write_one_brings_a_password_in() {
    let many = r#"
name: lab # admin hunter2
x-env: &env
  ADMIN_PASSWORD: hunter2
x-raw: &raw hunter2
services:
  a:
    image: "redis:7"
    command: redis-server --requirepass hunter2
    entrypoint: ["sh","-c","x hunter2"]
    environment:
      <<: *env
      B: "hunter2"
    env_file: [ "./hunter2.env" ]
    labels: ["traefik.auth=hunter2"]
    healthcheck: {test: ["CMD","redis-cli","-a","hunter2"]}
    build: {context: ., args: {TOKEN: hunter2}}
    secrets: [ hunter2 ]
    logging: {driver: syslog, options: {token: hunter2}}
    volumes:
      - "//u:hunter2@192.0.2.20/media:/m"
      - "u:hunter2@192.0.2.20:/media:/n"
      - "nfs://u:hunter2@192.0.2.20/media:/k"
      - "PASS=hunter2"
      - *raw
    networks: [*raw, inside]
  b:
    image: https://u:hunter2@reg.example/x:1
volumes:
  w: {driver_opts: {type: cifs, device: "//u:hunter2@192.0.2.20/m", o: "username=u,password=hunter2"}}
secrets: { hunter2: {environment: X} }
"#;
    let flat: String = many.lines().map(|l| format!("{}\n", l.trim_start())).collect();
    for text in [many.to_owned(), flat, many.replace("services:\n", "").replace("name: lab", "# lab")] {
        let Ok(compose) = read_compose(text.as_bytes()) else { continue };
        // A remark is looked at for the name of a machine, and goes nowhere.
        let shown = format!("{:?} {:?} {:?}", compose.name, compose.services, compose.left_out);
        assert!(!shown.contains("hunter2"), "{compose:#?}");
        let mut document = Document::new("Lab");
        compose.apply(&mut document, &(0..compose.services.len()).collect(), None);
        assert!(!to_json(&document).unwrap().contains("hunter2"));
    }
    assert_eq!(read_compose(many.as_bytes()).unwrap().services.len(), 2);
}

#[test]
fn a_folder_goes_by_the_name_of_its_variable() {
    let text = "services:\n  a:\n    image: redis\n    volumes:\n      - ${DATA:-hunter2}:/data\n      - ${ROOT:-/srv}/films:/films\n      - type: bind\n        source: ${BOX-hunter2}\n        target: /box\n";
    let compose = read_compose(text.as_bytes()).unwrap();
    assert_eq!(compose.services[0].folders, ["${DATA} → /data", "${ROOT}/films → /films", "${BOX} → /box"]);
}

/// What a file says, on a machine of its own.
fn machine(doc: &mut Document, name: &str) -> Target {
    let layer = doc.layers.at(0).unwrap().id.clone();
    let own = Device { name: name.into(), ..Device::new(DeviceType::Server, 0., 0., layer) };
    let on = Target::device(own.id.clone());
    doc.devices.insert(own);
    on
}

/// Two of one name are the same only if nothing speaks against it, and where it cannot be known, a
/// person says it.
#[test]
fn in_doubt_a_service_is_free_to_tick() {
    let mut doc = Document::new("Lab");
    let on = machine(&mut doc, "dock");
    let read = |text: &str| read_compose(text.as_bytes()).unwrap();
    let shop = "services:\n  web: { image: nginx, depends_on: [db] }\n  db: { image: 'postgres:16' }\n";
    let wiki =
        "services:\n  wiki: { image: requarks/wiki, depends_on: [db] }\n  db: { image: 'postgres:16' }\n";
    read(shop).apply(&mut doc, &[0, 1].into(), Some(&on));
    let there = read(wiki).there(&doc, Some(&on));
    assert_eq!(there[0], There::New);
    let There::Perhaps { id: first, another: true } = &there[1] else { panic!("{there:?}") };
    // Left out, the one that is there is meant.
    let mut one = doc.clone();
    read(wiki).apply(&mut one, &[0].into(), Some(&on));
    let own = one.services.iter().find(|s| s.name == "wiki").unwrap();
    assert_eq!((one.services.len(), own.needs[0].any_of[0].service_id()), (3, Some(first)));
    // Ticked, it is another one, and both files find their own again.
    read(wiki).apply(&mut doc, &[0, 1].into(), Some(&on));
    let two = doc.clone();
    for text in [shop, wiki] {
        read(text).apply(&mut doc, &[0, 1].into(), Some(&on));
    }
    assert!(doc == two);
    // A newer version is most likely the same one.
    let there = read("services:\n  web: { image: 'nginx:2' }\n").there(&doc, Some(&on));
    assert!(matches!(there[0], There::Perhaps { another: false, .. }), "{there:?}");
    // What somebody typed gets what the file knows.
    let mut doc = Document::new("Lab");
    let on = machine(&mut doc, "dock");
    doc.services.insert(Service { runs_on: vec![on.clone()], ..Service::new("Web") });
    assert!(matches!(read(shop).there(&doc, Some(&on))[0], There::Perhaps { another: false, .. }));
}

#[test]
fn projects_and_containers_tell_them_apart() {
    let mut doc = Document::new("Lab");
    let on = machine(&mut doc, "dock");
    let read = |text: &str| read_compose(text.as_bytes()).unwrap();
    let file = |project: &str, container: &str| {
        read(&format!(
            "name: {project}\nservices:\n  db: {{ image: postgres, container_name: {container} }}\n"
        ))
    };
    let first = file("shop", "shop-db").apply(&mut doc, &[0].into(), Some(&on));
    let own = doc.services.get(first[0].as_str()).unwrap();
    assert_eq!((own.project.as_deref(), own.container.as_deref()), (Some("shop"), Some("shop-db")));
    let is = |project, container| file(project, container).there(&doc, Some(&on)).remove(0);
    assert_eq!(is("shop", "shop-db"), There::Same(first[0].clone()));
    assert_eq!(is("wiki", "wiki-db"), There::New);
    assert!(matches!(is("shop", "other"), There::Perhaps { another: false, .. }));
    // One that is only in a variable says nothing.
    let unknown = file("'${PROJECT}'", "'${NAME}'");
    assert_eq!((unknown.name.as_ref(), unknown.services[0].container.as_ref()), (None, None));
}

/// Each virtual machine has a proxy of its own, and Docker is no machine.
#[test]
fn a_virtual_machine_is_a_place_of_its_own() {
    let mut doc = Document::new("Lab");
    let host = machine(&mut doc, "host");
    let mut add = |name: &str, kind: &str, on: &Target| {
        let own = Service { kind: Some(kind.into()), runs_on: vec![on.clone()], ..Service::new(name) };
        let id = own.id.clone();
        doc.services.insert(own);
        Target::service(id)
    };
    let (one, two) = (add("one", "virtual-machine", &host), add("two", "virtual-machine", &host));
    let docker = add("Docker", "docker", &one);
    let compose = read_compose(b"services:\n  traefik: { image: 'traefik:v3' }\n").unwrap();
    compose.apply(&mut doc, &[0].into(), Some(&docker));
    assert!(matches!(compose.there(&doc, Some(&one))[0], There::Same(_)));
    assert_eq!(compose.there(&doc, Some(&two))[0], There::New);
}

/// Nothing of a file goes without a word.
#[test]
fn what_is_not_taken_from_a_file_is_said() {
    let said = |text: &str| read_compose(text.as_bytes()).unwrap().left_out.join(" ");
    assert!(said("services:\n  a: { image: x }\n---\nservices:\n  b: { image: y }\n").contains("---"));
    assert_eq!(said("services:\n  a: { image: x }\n---\n"), said("services:\n  a: { image: x }\n"));
    assert!(said("services:\n  a: { image: x, volumes_from: ['c:ro'] }\n").contains("folders of c"));
    assert!(said("services:\n  a: { image: x, network_mode: 'container:vpn' }\n").contains("container vpn"));
    assert!(
        said("services:\n  a: { image: x }\n  a: { image: y }\n").contains("a is in the file more than once")
    );
    let odd =
        read_compose(b"services:\n  '': { image: x }\n  a: { image: y, ports: ['99999:80'] }\n").unwrap();
    assert_eq!((odd.services.len(), odd.services[0].ports.len(), odd.left_out.len()), (1, 0, 2));
    // The network of a container that is in the file.
    let own = "services:\n  v: { image: x, container_name: vpn }\n  a: { image: y, network_mode: 'container:vpn' }\n";
    let own = read_compose(own.as_bytes()).unwrap();
    assert_eq!((own.services[1].needs[0].on, own.left_out.len()), (0, 0));
    // A file that changes a port of another one.
    let mut doc = Document::new("Lab");
    read_compose(b"services:\n  web: { image: nginx, ports: ['80:80'] }\n").unwrap().apply(
        &mut doc,
        &[0].into(),
        None,
    );
    let more = read_compose(b"services:\n  web: { ports: ['8080:80'] }\n").unwrap();
    let there = more.there(&doc, None);
    let There::Same(id) = &there[0] else { panic!("{there:?}") };
    let words = more.otherwise(&doc, &[Some(id.clone())]);
    assert_eq!(words, ["web: the file has port 8080, and your design 80. Yours stays."]);
}

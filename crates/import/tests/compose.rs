//! Docker Compose files, honest and hostile.

#![allow(clippy::unwrap_used)]

use std::{collections::HashSet, time::Instant};

use nexmap_import::{Compose, ImportError, looks_like_compose, read_compose};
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
    // Of what makes no sense, the rest is still read.
    let odd = "services:\n  a: 7\n  b: [x]\n  c: {image: [1], ports: {a: b}, depends_on: 5, volumes: x}\n  ? {q: r}\n  : 1\n";
    assert_eq!(read_compose(odd.as_bytes()).unwrap().services.len(), 4);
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

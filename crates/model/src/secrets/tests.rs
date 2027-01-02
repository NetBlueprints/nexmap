use std::time::{Duration, Instant};

use super::*;
use crate::{Device, DeviceType, Document, Editor};

/// The samples have a mark in the middle of what other programs would take for a real one.
fn real(text: &str) -> String {
    text.replace('¦', "")
}

pub(super) fn samples(name: &str) -> String {
    let at = format!("{}/tests/secrets/{name}.txt", env!("CARGO_MANIFEST_DIR"));
    real(&std::fs::read_to_string(at).unwrap())
}

fn left(text: &str, care: Care) -> String {
    without(text, &secrets(text, care))
}

/// The made-up secret of the samples.
fn holds(text: &str) -> bool {
    ["Zq7mark", "zebrafinch", "4711"].iter().any(|m| text.contains(m))
}

/// What is known to pass: nothing beside it says what it is, or it is a word that people say.
#[test]
fn bulk_is_looked_at_closely() {
    let known = [
        "password zebrafinch",
        "Wi-Fi password zebrafinch",
        "password is zebrafinch",
        "password correct horse zebrafinch staple",
        "login admin Zq7mark",
        "user pi, Zq7mark",
        "Wi-Fi: Home / Zq7mark",
        "pin 4711",
        "door code 4711",
        // Public ones.
        "ssh-ed25519 AAAAZq7mark robin@desk",
    ];
    let all = samples("lines");
    assert!(all.lines().count() > 240);
    let passes: Vec<&str> = all.lines().filter(|l| holds(&left(l, Care::Strict))).collect();
    assert_eq!(passes, known);
    let all = samples("blocks");
    let passes: Vec<&str> = all.split("%%\n").filter(|b| holds(&left(b, Care::Strict))).collect();
    // A quote that is not closed ends with its line. Then the mark in a word before it, and a
    // certificate, which is there to be shown.
    assert_eq!(passes.len(), 4, "{passes:#?}");
    assert!(passes[0].starts_with("password: \"first") && passes[1].starts_with("data: Zq7mark"));
    assert!(passes[2].contains("CERTIFICATE") && passes[3].contains("password <strong>zebrafinch"));
}

#[test]
fn ordinary_notes_and_ambiguous_settings() {
    let all = samples("ordinary");
    assert!(all.lines().count() > 380);
    for care in [Care::Plain, Care::Strict] {
        let held: Vec<_> = all.lines().filter(|line| !secrets(line, care).is_empty()).collect();
        // An export treats a name as a possible password and an underscore as part of
        // a setting. Keep track of exactly which ordinary notes that costs.
        let expected: &[&str] = match care {
            Care::Plain => &[],
            Care::Strict => &[
                "Password: Robin",
                "primary_key: id",
                "foreign_key: site_id",
                "key_length: 4096",
                "Admin password: Dan, 555-0100",
            ],
        };
        assert_eq!(held, expected, "{care:?}");
        // The same lines, and only those, in a note of several hundred lines.
        let lines: Vec<_> = all.lines().collect();
        let together: Vec<_> = secrets(&all, care).iter().map(|s| lines[s.line]).collect();
        assert_eq!(together, expected, "{care:?}");
    }
}

#[test]
fn what_plainly_is_one_is_seen_in_what_somebody_typed() {
    let all = samples("lines");
    let seen = all.lines().filter(|l| !holds(&left(l, Care::Plain))).count();
    assert!(seen > 150, "{seen}");
    for text in [
        "password: Zq7mark",
        "pw: Zq7mark",
        "Wi-Fi password: Zq7mark, on the board",
        "DB_PASSWORD=Zq7mark",
        "Password for the NAS: Zq7mark",
        "https://admin:Zq7mark@nas.example/",
        "Password:\nZq7mark",
    ] {
        assert_eq!(secrets(text, Care::Plain).len(), 1, "{text}");
    }
}

/// Never the secret itself, and enough to find it by.
#[test]
fn it_is_named_by_its_line_and_what_stands_before_it() {
    for text in samples("lines").lines().chain(samples("blocks").split("%%\n")) {
        for care in [Care::Strict, Care::Plain] {
            for own in secrets(text, care) {
                assert!(!holds(&own.begins), "{text:?}: {}", own.begins);
                assert!(own.begins.contains('…') && own.begins.len() > 4, "{text:?}: {}", own.begins);
            }
        }
    }
    let text = "nas: NAS\n  DB_PASSWORD=Zq7mark\nrouter: router, password: Zq7mark";
    let found = secrets(text, Care::Strict);
    let told: Vec<_> = found.iter().map(|s| (s.line, s.begins.as_str())).collect();
    assert_eq!(told, [(1, "DB_PASSWORD=…"), (2, "password: …")]);
    assert_eq!(without(text, &found), "nas: NAS\nrouter: router");
    assert_eq!(blanked(text, &found), "nas: NAS\n\nrouter: router");
    // One that is kept is not touched.
    assert_eq!(without(text, &found[1..]), "nas: NAS\n  DB_PASSWORD=Zq7mark\nrouter: router");
    assert_eq!(left("docker run -e DB_PASS=Zq7mark postgres", Care::Strict), "docker run -e  postgres");
    assert_eq!(left("postgres://app:Zq7mark@db/shop", Care::Strict), "postgres://db/shop");
    let page = "<p>Upstairs</p><p>Wi-Fi <b>password:</b> Zq7mark</p><p>By the door</p>";
    assert_eq!(left(page, Care::Plain), "<p>Upstairs</p><p><b></b></p><p>By the door</p>");
}

/// What anybody could paste, in no time and with no deep calls.
#[test]
fn a_line_of_a_megabyte_and_a_note_of_five_are_looked_through_at_once() {
    let long = |part: &str, size: usize| part.repeat(size / part.len() + 1);
    let odd = [
        "DB_PASS=a1 ",
        "password: ",
        "a=b=c:",
        "\"",
        "password: \"a1b2c3 ",
        "https://a:b@",
        "<b",
        "<b>",
        "&amp;",
        "password password ",
        "x,y;z|",
        "\\",
        "(",
        "Password for ",
        "--token ",
        "é: 密码：",
        "WIFI:P:",
        "?a=b&",
        "password\t",
        "-----BEGIN ",
        "a:",
        "@",
        "//",
        "key ",
        "Aa1Bb2Cc3",
    ];
    for part in odd {
        for care in [Care::Strict, Care::Plain] {
            let line = long(part, 1_000_000);
            let began = Instant::now();
            let found = secrets(&line, care);
            let out = without(&line, &found);
            assert!(out.len() <= line.len());
            assert!(began.elapsed() < Duration::from_secs(6), "{part:?} took {:?}", began.elapsed());
        }
    }
    let note = long("Upstairs, by the door\npassword: Zq7mark\nDB_PASS=a1 and more\n<p>a</p>\n", 5_000_000);
    let began = Instant::now();
    let found = secrets(&note, Care::Plain);
    assert!(found.len() > 50_000);
    assert!(!holds(&without(&note, &found)));
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
}

fn with(notes: &str) -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    let own = Device {
        id: "nas".into(),
        name: "NAS".into(),
        notes: Some(notes.into()),
        ..Device::new(DeviceType::Nas, 0., 0., layer)
    };
    document.devices.insert(own);
    document
}

/// What somebody types is theirs: no edit, no undo and no file changes a letter of it.
#[test]
fn an_edit_keeps_each_line_letter_for_letter() {
    let all = format!("{}\n{}\n{}", samples("ordinary"), samples("lines"), samples("blocks"));
    let mut editor = Editor::new(with(""));
    for line in all.lines() {
        editor.edit("Notes", |d| {
            d.devices.update("nas", |own| own.notes = Some(line.to_owned()));
            d.project.description = line.to_owned();
        });
        let now = |e: &Editor| e.document().devices.get("nas").unwrap().notes.clone().unwrap();
        assert_eq!(now(&editor), line);
        editor.undo();
        editor.redo();
        assert_eq!((now(&editor).as_str(), editor.document().project.description.as_str()), (line, line));
    }
    editor.edit("Notes", |d| {
        d.devices.update("nas", |own| own.notes = Some(all.clone()));
    });
    let saved = crate::load(crate::to_json(editor.document()).unwrap().as_bytes()).unwrap().document;
    assert_eq!(saved.devices.get("nas").unwrap().notes.as_deref(), Some(all.as_str()));
}

#[test]
fn a_design_says_where_they_are_and_gives_a_copy_without() {
    let mut document = with("Upstairs\npassword: Zq7mark");
    document.project.description = "Wi-Fi key: Zq7mark".into();
    let mut note = crate::CanvasObject::text(0., 0., "", "layer".into());
    if let crate::ObjectContent::Text { blocks, .. } = &mut note.content {
        let bold = crate::Span { text: "Wi-Fi password: ".into(), marks: vec![crate::Mark::Bold] };
        let plain = crate::Span { text: "Zq7mark".into(), marks: Vec::new() };
        *blocks = vec![
            crate::Block::Paragraph {
                spans: vec![crate::Span { text: "Hello".into(), marks: vec![] }],
                align: None,
            },
            crate::Block::Paragraph { spans: vec![bold, plain], align: None },
        ];
    }
    document.objects.insert(note);
    let told: Vec<String> = document.secrets(Care::Plain).iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "The project, description: Wi-Fi key: …",
            "NAS, notes, line 2: password: …",
            "A note, notes, line 2: Wi-Fi password: …"
        ]
    );
    let clean = document.without_secrets(Care::Plain);
    let text = crate::to_json(&clean).unwrap();
    // Only the word that is in it: a day or an id may well have the digits of the others.
    let holds = |text: &str| text.contains("Zq7mark");
    assert!(!holds(&text) && text.contains("Upstairs") && text.contains("Hello"));
    assert!(holds(&crate::to_json(&document).unwrap()), "the design stays as it is");
    let ordinary = with("Password: ask Robin");
    assert_eq!(ordinary.without_secrets(Care::Strict), ordinary);
}

/// How people really keep them: a name in one column, and the password in another.
#[test]
fn a_row_is_judged_as_a_whole() {
    for row in [
        "Wi-Fi password\tZq7mark",
        "Wi-Fi password\tother\tzebrafinch",
        "| Guest Wi-Fi password | upstairs | Zq7mark |",
        "Admin password;fw;Zq7mark;changed in May",
        "fw,Admin password,Zq7mark,since May",
        "API key\tthe weather\tZq7mark",
    ] {
        let found = secrets(row, Care::Strict);
        assert_eq!(found.len(), 1, "{row}");
        assert_eq!(without(&format!("a\n{row}\nb"), &secrets(&format!("a\n{row}\nb"), Care::Strict)), "a\nb");
        assert!(!holds(&found[0].begins) && found[0].begins.ends_with(": …"), "{}", found[0].begins);
    }
    for row in [
        "Wi-Fi password\tin the safe",
        "Wi-Fi password\tBitwarden",
        "| Admin password | Robin |",
        "Password policy;14 characters;every year",
        "Password server\tvault-01\t192.0.2.4",
        "Admin password, ask Robin, upstairs",
        "Key cabinet\t2nd floor",
    ] {
        assert_eq!(secrets(row, Care::Strict), [], "{row}");
    }
    let mut own = with("Zq7mark");
    own.devices.update("nas", |d| d.name = "Wi-Fi password".into());
    let told: Vec<String> = own.secrets(Care::Plain).iter().map(ToString::to_string).collect();
    assert_eq!(told, ["Wi-Fi password, notes: Wi-Fi password: …"]);
    assert_eq!(own.without_secrets(Care::Plain).devices.get("nas").unwrap().notes.as_deref(), Some(""));
}

/// Kinds that a check by somebody else found missing, each written anew here.
#[test]
fn more_ways_to_write_one_down() {
    for (text, keeps) in [
        ("env:\n  - name: DB_PASSWORD\n    value: Zq7mark\n  - name: TZ\n    value: Europe", "TZ"),
        ("Server=db1;User ID=shop;Password=Zq7mark;Database=shop", "Database=shop"),
        ("//nas/media username=films,password=Zq7mark,vers=3.0", "vers=3.0"),
        ("password=Zq7mark,username=films", "username=films"),
        ("requirepass Zq7mark\nmaxmemory 2gb", "maxmemory 2gb"),
        ("docker login reg.example -u films -p Zq7mark", "docker login reg.example -u films"),
        ("alerts: https://chat.example/api/webhooks/11822/Zq7mark", "https://chat.example"),
        ("https://api.telegram.example/bot11822:Zq7mark/sendMessage", "https://api.telegram.example"),
        ("Passwort Fritzbox: Zq7mark", ""),
        ("Mot de passe wifi: Zq7mark", ""),
        ("passord: Zq7mark", ""),
        ("비밀번호: Zq7mark", ""),
        ("كلمة المرور: Zq7mark", ""),
        ("| Password | Zq7mark |", ""),
        ("| Host | nas |\n| Password | Zq7mark |\n| Room | attic |", "attic"),
        ("vlan 30 guest-pw-Zq7mark", "vlan 30"),
        ("printer_psk_Zq7mark", ""),
    ] {
        let left = left(text, Care::Strict);
        assert!(!holds(&left) && left.contains(keeps), "{text:?} left {left:?}");
    }
    for text in [
        "Rotate the Wi-Fi password: Q3/2026",
        "パスワード: 金庫の中",
        "密码：在保险箱里",
        "비밀번호: 금고 안에",
        "Password | Notes",
        "guest-network-2",
        "name: password",
    ] {
        assert_eq!(secrets(text, Care::Strict), [], "{text}");
    }
}

/// The value goes, and what stands after it stays. Nothing on the lines below is touched.
#[test]
fn nothing_else_goes_with_it() {
    let left = |t: &str| left(t, Care::Strict);
    assert_eq!(left("nas: NAS, password: Zq7mark, 192.0.2.5, 4x 1G"), "nas: NAS, 192.0.2.5, 4x 1G");
    assert_eq!(left("nas: NAS, pw Zq7mark, 192.0.2.5"), "nas: NAS, 192.0.2.5");
    assert_eq!(left("ap: password: \"Zq7 mark\" upstairs"), "ap:  upstairs");
    // Where it ends nobody can say, so the rest goes too, and that is told.
    let found = secrets("nas: password: Zq7mark for guests", Care::Strict);
    assert_eq!(found[0].begins, "password: … (and the rest of the line)");
    let open = "nas: NAS, 192.0.2.5, password: \"Zq7mark\nprinter: printer\nfw: firewall";
    assert_eq!(left(open), "nas: NAS, 192.0.2.5\nprinter: printer\nfw: firewall");
    let key =
        real("a\n--¦---BEGIN RSA PRIVATE KEY-----\nZq7mark0123456789abcdef\nQ0==\nnas: NAS\nfw: firewall");
    assert_eq!(left(&key), "a\nnas: NAS\nfw: firewall");
    let key = real("--¦---BEGIN RSA PRIVATE KEY-----\nZq7mark\n-----END RSA PRIVATE KEY-----\nnas: NAS");
    assert_eq!(left(&key), "nas: NAS");
}

/// A new field with text in it fails here until somebody puts it where files are read, and with
/// that among what is looked through before an export.
#[test]
fn every_text_of_the_model_is_known_to_what_looks_through_it() {
    let source = include_str!("../types.rs");
    let known: std::collections::HashSet<&str> = crate::text_fields().into_iter().map(|f| f.1).collect();
    // Texts that no person writes, or that are looked through in another way.
    let decided = [
        "text",
        "href",
        "color",
        "fill",
        "stroke",
        "appVersion",
        "invariants",
        "enforcedRules",
        "joinChoices",
        "fromRole",
        "toRole",
        "look",
        "suggested",
        "id",
    ];
    let mut count = 0;
    for line in source.lines() {
        let Some((name, kind)) = line.trim().strip_prefix("pub ").and_then(|l| l.split_once(": ")) else {
            continue;
        };
        if !kind.contains("String") || name.contains(['(', ' ']) {
            continue;
        }
        count += 1;
        let mut words = name.trim_start_matches("r#").split('_');
        let first = words.next().unwrap_or_default().to_owned();
        let camel = words.fold(first, |out, w| out + &w[..1].to_uppercase() + &w[1..]);
        let is_known = known.contains(camel.as_str()) || decided.contains(&camel.as_str());
        assert!(is_known, "{name}: {kind} is text that load.rs does not name");
    }
    assert!(count > 60, "{count}");
}

/// Eight times as long takes about eight times as long, whatever is repeated, and five megabytes
/// are nothing.
#[test]
fn the_time_grows_with_the_length_and_no_faster() {
    let odd = [
        "password for x:",
        "password for x: ",
        "password: 'a",
        "password: 'a ",
        "password: \"a\\\" ",
        "password: a1, ",
        "password: a1,",
        "a: : = ",
        "--token \" ",
        "mot de passe de la ",
        "key=\"ApiKey\" ",
        "define('DB_PASSWORD', ",
        "password for the nas ",
        "-----BEGIN PRIVATE KEY\n",
        "$argon2id$v=19$m=1,t=2,",
        "https://a:b",
        "a@b:c",
        "x;y=",
        "password: \\",
    ];
    for part in odd {
        for care in [Care::Strict, Care::Plain] {
            // Others work on the same computer, so the best of a few counts, and of more where that is
            // not enough. What grows with the square takes 64 times as long, each time.
            let [mut short, mut long] = [Duration::MAX; 2];
            let holds = (0..12).any(|round| {
                short = short.min(time_of(part, 25_000, care));
                long = long.min(time_of(part, 200_000, care));
                round > 1 && long < short * 18 + Duration::from_millis(5)
            });
            assert!(holds, "{part:?} {care:?}: {short:?}, then {long:?}");
        }
    }
    // Against its own time for less, as a limit in seconds says more about the computer. It is 25
    // times as long; what grows with the square would take 625 times as long.
    std::thread::scope(|all| {
        for parts in odd.chunks(odd.len().div_ceil(4)) {
            all.spawn(move || {
                for part in parts {
                    let short = time_of(part, 200_000, Care::Strict);
                    let long = time_of(part, 5_000_000, Care::Strict);
                    assert!(long < short * 100, "{part:?}: {short:?}, then {long:?}");
                }
            });
        }
    });
}

fn time_of(part: &str, size: usize, care: Care) -> Duration {
    let text = part.repeat(size / part.len() + 1);
    let began = Instant::now();
    let found = secrets(&text, care);
    assert!(without(&text, &found).len() <= text.len());
    began.elapsed()
}

/// No part of one comes in unmentioned: after a comma it goes on, up to a fact.
#[test]
fn after_a_comma_only_what_is_known_stays() {
    for (text, stays) in [
        ("password: Zq7mark, c3d4, 10.0.0.5", "10.0.0.5"),
        ("nas: NAS, password: Zq7mark, second4711part, room: attic, 4x 1G", "nas: NAS, room: attic, 4x 1G"),
        ("password: Zq7mark, printer", "printer"),
        ("password: Zq7mark, 24 ports", "24 ports"),
        ("password: Zq7mark, https://nas.example/", "https://nas.example/"),
        ("password: Zq7mark, aa:bb:cc:00:11:22", "aa:bb:cc:00:11:22"),
        ("password: Zq7mark, on the board", ""),
        ("pw Zq7mark, with4711comma", ""),
        ("password=Zq7mark,b2zebrafinch", ""),
        ("password: \"Zq7\\\"zebrafinch\", printer", "printer"),
        ("password: \"Zq7 \\\"zebrafinch 4711\", printer", "printer"),
        ("DB_PASSWORD='Zq7mark', next one", "next one"),
        ("DB_PASS=Zq7mark, c3d4", ""),
        ("nas: NAS, DB_PASS=Zq7mark, c3d4zebrafinch, 10.0.0.5", "nas: NAS, 10.0.0.5"),
        ("--password Zq7mark, c3d4zebrafinch", ""),
        ("--password=Zq7mark, c3d4zebrafinch, 10.0.0.5", "10.0.0.5"),
        ("user: joe, password: Zq7mark, 10.0.0.5", "user: joe, 10.0.0.5"),
        ("login: joe / Zq7mark, 10.0.0.5", "10.0.0.5"),
    ] {
        let found = secrets(text, Care::Strict);
        let left = without(text, &found);
        assert!(!left.trim_start().starts_with(','), "{text} left {left:?}");
        assert_eq!(left.trim_start(), stays, "{text}");
        if text.contains("c3d4") || text.contains("board") {
            assert!(found[0].begins.ends_with(')'), "it is said: {}", found[0].begins);
        }
    }
    // Known forms go whole, whatever signs they have.
    let hash = "$argon2id$v=19$m=65536,t=3,p=4$c29tZXNhbHQ$Zq7mark";
    for text in [hash.to_owned(), format!("hash {hash} of the NAS"), format!("hash: {hash}, 10.0.0.5")] {
        let left = left(&text, Care::Strict);
        assert!(!holds(&left) && !left.contains("t=3") && !left.contains("c29t"), "{text} left {left}");
    }
    assert_eq!(left(&format!("x {hash} y"), Care::Strict), "x  y");
}

/// A name for signing in, a colon or a stroke, and one word that looks like nothing else. A
/// plain word may be anything, and stays.
#[test]
fn a_sign_in_is_known_by_its_two_halves() {
    let told = ["Tulpen¦feld88", "Geheim¦-1234", "zq7¦mark88", "s0mmer¦!haus"].map(real);
    for value in &told {
        for text in [
            format!("admin / {value}"),
            format!("router: router, admin / {value}"),
            format!("Admin: {value}"),
            format!("root/{value}"),
            format!("benutzer / {value}"),
            format!("usuario / {value}"),
            format!("user / {value}, 10.0.0.5"),
            format!("login mira:{value}"),
            format!("Login mira / {value}"),
            format!("the box (login mira:{value}) upstairs"),
        ] {
            let found = secrets(&text, Care::Strict);
            assert!(!without(&text, &found).contains(value.as_str()), "{text}");
            assert!(found.iter().all(|s| !s.begins.contains(value.as_str())), "{found:?}");
            assert!(!text.contains("10.0.0.5") || without(&text, &found).contains("10.0.0.5"));
        }
        assert!(secrets(&format!("admin / {value}"), Care::Plain).is_empty(), "typed by hand it stays");
    }
    // Where the name itself may follow, it takes more to be sure.
    assert!(!secrets(&format!("user: {}", told[0]), Care::Strict).is_empty());
    for text in [
        "admin / tulip",
        "admin / read-only",
        "admin / nas-01",
        "admin / 10.0.0.5",
        "admin / 443/tcp",
        "admin / web2",
        "admin / v2.4b1",
        "admin / 7.4.2-rc1",
        "admin / 27Dec2026",
        "admin / nas2.lan",
        "admin / robin2@mail.example",
        "admin / 10GbE",
        "admin / fe80::1",
        "admin / nas:8080",
        "root / sda1",
        "root / ~/films2",
        "user: mira82",
        "user: robin-2",
        "login: mira82",
        "login page / tulip",
        "docker login reg.example/films2",
        "docker login reg/films2",
        "VLAN 20 admin / vlan30",
        "user/group",
        "Login: SSO / passkey",
    ] {
        assert_eq!(secrets(text, Care::Strict), [], "{text}");
    }
}

#[test]
fn a_few_common_kinds_more() {
    for text in [
        "Password for the printer upstairs is Zq7mark",
        "The password for the guest Wi-Fi is Zq7mark.",
        "Mot de passe de la box du salon : Zq7mark",
        "Contraseña de la red: Zq7mark",
        "办公室的密码：Zq7mark",
        "define('DB_PASSWORD', 'Zq7mark');",
        "define( \"AUTH_KEY\", \"Zq7 mark\" );",
        "<add key=\"ApiKey\" value=\"Zq7mark\" />",
        "key=\"ApiKey\" value=\"Zq7mark\"",
        "AccountName=films;AccountKey=Zq7mark==;EndpointSuffix=example",
        "kubectl create secret generic db --from-literal=password=Zq7mark",
        "snmpwalk -v2c -c Zq7mark 192.0.2.1",
        "rootpw Zq7mark",
    ] {
        let left = left(text, Care::Strict);
        assert!(!holds(&left) && !left.contains("Zq7"), "{text} left {left:?}");
    }
    for text in [
        "API key for weather, free tier, 1000 calls a day",
        "admin:x:1000:1000:Admin:/home/admin:/bin/bash",
        "root:x:0:0:root:/root:/bin/bash",
        "snmpwalk -v2c -c public 192.0.2.1",
        "The password for the NAS is in the safe",
        "The password for the NAS: ask Robin, 192.0.2.4",
    ] {
        assert_eq!(secrets(text, Care::Strict), [], "{text}");
    }
}

/// A key without an end takes its own lines, and stops where the next one begins.
#[test]
fn a_key_without_an_end_takes_no_lines_of_others() {
    let text = real(
        "--¦---BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEAZq7mark0\nUpstairsInTheOldHallway\n\
         --¦---BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEAZq7mark1\n--¦---END RSA PRIVATE KEY-----\nnas: NAS",
    );
    assert_eq!(left(&text, Care::Strict), "UpstairsInTheOldHallway\nnas: NAS");
}

#[test]
fn what_is_shown_has_a_mark_in_its_place() {
    assert_eq!(hidden("nas, pw: Zq7mark"), "nas, …");
    assert_eq!(hidden("NAS upstairs"), "NAS upstairs");
}

/// Where a line break got lost, the word that announces a secret stands glued to the one before.
#[test]
fn a_word_glued_to_the_one_before_is_known() {
    for (before, line) in [
        ("Old one", "pw: Zq7mark"),
        ("Spare", "snmp-server community Zq7mark RO"),
        ("Spare", "snmp-server community zebrafinch RO"),
        ("Core of 2019", "enable secret zebrafinch"),
        ("Upstairs.", "enable secret 5 $1$Zq7mark$abc"),
        ("Call Mia", "username robin password zebrafinch"),
        ("Call Mia", "username robin privilege 15 secret 9 $9$Zq7mark"),
        ("Call Mia", "admin password Zq7mark"),
        ("Attic", "wifi key: Zq7mark"),
        ("Lobby", "PIN: 4711"),
        ("Lobby", "pin: 4711"),
        ("Spare switch", " key 7 0822455D0AZq7mark"),
        ("Rack 4", " key 7 0822455D0AZq7mark"),
        ("Attic", "tacacs-server host 192.0.2.5 key 7 0822Zq7mark"),
        ("Attic", "tacacs-server key zebrafinch"),
        ("Attic", "neighbor 192.0.2.5 password zebrafinch"),
        ("Attique", "mot de passe: Zq7mark"),
        ("Attic", "密码: Zq7mark"),
        ("Attic", "admin / Zq7mark"),
        ("Attic", "login mira:Zq7mark"),
        ("Old one", "gh¦p_abcdefghij0123456789Zq7mark"),
        ("Old one", "$6$salt$Zq7mark"),
    ] {
        // The same goes as from the line by itself, and the word before it stays.
        let line = real(line);
        let own = left(&line, Care::Strict);
        assert!(!holds(&own), "{line}");
        let text = format!("{before}{}", line.trim_start());
        assert_eq!(left(&text, Care::Strict).trim_end(), format!("{before}{}", own.trim()), "{text}");
    }
    // What plainly is one, also in what somebody typed.
    assert_eq!(left("Old onepw: Zq7mark", Care::Plain), "Old one");
}

/// Every word that announces one, after a word, a figure and a full stop, with what follows it as
/// it does when it stands alone.
#[test]
fn every_word_that_announces_one_is_known_at_the_end_of_another() {
    let names = [names::PASSWORD, names::ABROAD, names::JOINED].into_iter().flatten();
    let mut lines: Vec<String> = names.map(|w| format!("{w}: Zq7mark")).collect();
    lines.extend(names::KEYWORDS.iter().map(|w| format!("{w} Zq7mark")));
    lines.extend(names::KEYS.iter().map(|w| format!("{w} key: Zq7mark")));
    lines.extend(names::KEYS.iter().map(|w| format!("{w}-key: Zq7mark")));
    for line in [
        "pass: Zq7mark",
        "wpa: Zq7mark",
        "wpa2: Zq7mark",
        "wpa3: Zq7mark",
        "luks: Zq7mark",
        "snmp: Zq7mark",
        "community: Zq7mark",
        "snmp community Zq7mark",
        "schlüssel: Zq7mark",
        "wi-fi key: Zq7mark",
        "pre-shared key: Zq7mark",
        "password - Zq7mark",
        "enable secret zebrafinch",
        "enable password 7 0822Zq7mark",
        "username robin password zebrafinch",
        "username robin secret 5 $1$Zq7mark",
        "snmp-server community zebrafinch RO",
        "snmp-agent community read cipher zebrafinch",
        "radius-server key zebrafinch",
        "tacacs-server host 192.0.2.5 key zebrafinch",
        "crypto isakmp key zebrafinch address 192.0.2.5",
        "neighbor 192.0.2.5 password zebrafinch",
        "vtp password zebrafinch",
        "ntp authentication-key 1 md5 zebrafinch",
        "standby 1 authentication md5 key-string zebrafinch",
        "local-user robin password irreversible-cipher zebrafinch",
        "key 7 0822455D0AZq7mark",
        "admin / Zq7mark",
        "root: Zq7mark",
        "administrator / Zq7mark",
        "login mira:Zq7mark",
    ] {
        lines.push(line.into());
    }
    let (mut alone, mut lost) = (Vec::new(), Vec::new());
    for line in &lines {
        // Some say it of themselves only with other words beside them, or in an indented line.
        let is_known = !holds(&left(line, Care::Strict)) || line.starts_with("key ");
        if !is_known {
            alone.push(line.as_str());
            continue;
        }
        let first = line.chars().next().unwrap();
        let capital = format!("{}{}", first.to_uppercase(), &line[first.len_utf8()..]);
        for before in ["Atti", "Old one", "Spare switch", "Shelf 3", "Call Mia.", "(attic)", "Büro", "ATTIC"]
        {
            for line in [
                line,
                &capital,
                &line.to_uppercase().replace("ZQ7MARK", "Zq7mark").replace("ZEBRAFINCH", "zebrafinch"),
            ] {
                let text = format!("{before}{line}");
                // "draws 4711" and "laws 2025" end like this one, so it counts after a figure and a
                // sign, and in capitals after small letters.
                let is_said = line.to_lowercase().starts_with("aws") && !before.ends_with(['3', '.', ')']);
                if holds(&left(&text, Care::Strict)) && !is_said {
                    lost.push(text);
                }
            }
        }
    }
    assert_eq!((alone, lost), (vec![], vec![]));
}

/// The line after it may have been joined on too, with a name at its start.
#[test]
fn what_is_glued_behind_a_password_does_not_keep_it() {
    for line in [
        "enable secret zebrafinch9Gateway: 10.0.12.1",
        "enable secret zebrafinchGateway: 10.0.12.1",
        "Spareenable secret zebrafinchGateway: 10.0.12.1",
        "pw Zq7markGateway: 10.0.12.1",
        "Wi-Fi key Zq7markGateway: 10.0.12.1",
        "username admin password 7 Zq7markUplink: Gi1/0/48",
        "gh¦u_Zq7mark0123456789012345678901Uplink: Gi1/0/48",
        "Atticgh¦u_Zq7mark0123456789012345678901Uplink: Gi1/0/48",
        "password: zebrafinchUplink: Gi1/0/48",
        "Old onepw: zebrafinchUplink: Gi1/0/48",
        "snmp-server community zebrafinchUplink: Gi1/0/48",
        "password: Zq7markGateway: 10.0.12.1",
        "Atticadmin/Zq7mark",
        "Shelf 3admin/Zq7mark",
        "Attic--pass Zq7mark",
        "Attics¦k-ant-Zq7mark0123456789012345678901",
        "Atticmot de passe : Zq7mark",
        "Atticrecovery codes: Zq7mark",
        "Atticseed phrase: Zq7mark",
        "Atticbackup codes: Zq7mark",
        "Ask Mia! password: Zq7mark",
        "Ask Mia? password: Zq7mark",
        "Ask Mia!DB_PASSWORD_2: Zq7mark",
        "Ask Mia!bitlocker recovery key: Zq7mark",
        "Moved in MarchDB_PASSWORD_2: Zq7mark",
        "Passwords in KeePasspw: Zq7mark",
        "Rack 4PIN: 4711",
        "AtticCookie: session=Zq7mark",
        "Atticip ospf message-digest-key 1 md5 Zq7mark",
        "Atticline vty 0 4 password zebrafinch",
        "Atticset mgtuser admin phash Zq7mark",
        "Atticsnmp-server user mon grp v3 auth sha Zq7mark priv aes 128 Zq7mark",
        "Attic/snmp community set [ find default=yes ] name=Zq7mark",
        "Atticpassword manager user-name \"admin\" sha1 \"Zq7mark\"",
        "Wi-Fi key Zq7markchroot: /srv/named",
        "set private-key \"Zq7mark\"Tel: +49 30 5550123",
        "gl¦rt-Zq7mark0123456789012345Türschlüssel: Empfang",
    ] {
        let line = real(line);
        assert!(!holds(&left(&line, Care::Strict)), "{line}");
    }
    for line in [
        "Password: KeePass: folder network",
        "Password: BitLocker: ask Dan",
        "Ask Mia! Password: ask Dan",
        "Atticdisk-a1b2c3d4e5f6a7b8c9d0",
        "webadmin/tools",
        "Rack 3--4 cables",
        "Go online vty",
        "Reset password tomorrow",
        "Passwords in KeePass",
    ] {
        assert_eq!(secrets(line, Care::Strict), [], "{line}");
    }
}

/// Plain words that end like one, with what might follow them.
#[test]
fn plain_words_that_end_like_one_are_none() {
    let words = "monkey turnkey hockey whiskey passkey hotkey bypass compass trespass underpass spin hairpin \
                 8pin 24pin enclave autoclave laws draws paraphrase reenable online reset offset \
                 casino ship beetroot sweep swept topspin KeePass LastPass multipass desk-01 disk-7";
    for word in words.split_whitespace() {
        for after in [
            "",
            " 7 12",
            ": 4 left",
            " Gi1/0/12",
            " 4711",
            " 7 a1b2c3d4",
            ": A4-B7",
            ": room 12b",
            " community",
            " password",
        ] {
            for text in [format!("{word}{after}"), format!("The {word}{after} upstairs")] {
                for care in [Care::Strict, Care::Plain] {
                    assert_eq!(secrets(&text, care), [], "{care:?}: {text}");
                }
            }
        }
    }
    // Every ordinary line glued to every other.
    let all = samples("ordinary");
    let lines: Vec<&str> = all.lines().filter(|l| !l.trim().is_empty()).collect();
    let (mut seen, mut wrong) = (0, Vec::new());
    for (n, own) in lines.iter().enumerate() {
        for before in ["Attic", "Shelf 3", "Call Mia.", lines[(n * 7 + 3) % lines.len()]] {
            for text in [format!("{before}{own}"), format!("{before}{}", own.to_lowercase())] {
                seen += 1;
                if !secrets(&text, Care::Strict).is_empty() {
                    wrong.push(text);
                }
            }
        }
    }
    // A joined note can look like a setting or a one-word password, as in "web pass: friday".
    println!("Held {} of {seen}", wrong.len());
    assert!(seen > 2_500 && wrong.len() <= 225, "{seen} {} {wrong:#?}", wrong.len());
}

/// Whatever word stands before "pass", with a space or a stroke: nobody can list all that one
/// signs in to. Only the passes that one carries, and those of a test or a tool, are none.
#[test]
fn any_word_may_stand_before_pass_pin_or_code() {
    let things = "Guest Kamera Cameras Shop Backup Windows Domain RDP VNC BIOS PBX Phone PLC Alarm Synology \
                  MikroTik Hikvision Router AP Büro Solar Zorbulon";
    let mut kept = Vec::new();
    for thing in things.split_whitespace() {
        for name in ["pass", "Pass", "password", "Passwort", "kennwort", "wachtwoord", "contraseña", "senha"]
        {
            for value in
                ["Zq7mark", "zebrafinch", "zebrafinch, VLAN 20", "zebrafinch VLAN 20", "Zq7mark, attic"]
            {
                for (joint, sign) in [(" ", ": "), ("-", ": "), (" ", " = "), ("-", "="), (" ", ":")] {
                    let text = format!("{thing}{joint}{name}{sign}{value}");
                    if holds(&left(&text, Care::Strict)) {
                        kept.push(text);
                    }
                }
            }
        }
        for name in ["PIN", "code", "Code", "pincode", "código", "codice"] {
            for joint in [" ", "-"] {
                let text = format!("{thing}{joint}{name}: 4711");
                if left(&text, Care::Strict).contains("4711") {
                    kept.push(text);
                }
            }
        }
    }
    for text in
        ["Türcode: 4711", "Zugangscode: 4711", "Door code: 4711, side door", "user: admin, pass: zebrafinch"]
    {
        if holds(&left(text, Care::Strict)) || left(text, Care::Strict).contains("4711") {
            kept.push(text.into());
        }
    }
    assert!(kept.is_empty(), "{} {:#?}", kept.len(), &kept[..kept.len().min(40)]);
    for text in
        ["password: tulip, VLAN 20", "password: Tulip, VLAN 20", "password: tulip VLAN 20", "AP pass: tulip"]
    {
        let own = left(text, Care::Strict);
        assert!(!own.to_lowercase().contains("tulip"), "{own}");
        // What stands behind a comma stays where it is known for what it is.
        assert!(!text.contains(',') || own.contains("VLAN 20"), "{own}");
    }
    // These are ambiguous while typing. On export, err on the side of leaving them out.
    for line in ["8 pin: 4711", "Password: Robin, attic", "Password: Robin", "Password: LDAP"] {
        assert_eq!(secrets(line, Care::Plain), [], "{line}");
        assert_eq!(left(line, Care::Strict), "", "{line}");
    }
    for line in [
        "First pass: Zq7mark",
        "Parking pass: 4417",
        "Boarding pass: Tulip44",
        "Ski-pass: 4711",
        "By-pass: 4711",
        "Band-pass: 5150MHz",
        "Zip code: 80331",
        "Postcode: 80331",
        "Error code: 0x80070005",
        "Fehlercode: 4711",
        "QR code: on the lid",
        "Product code: CRS326",
        "Colour code: T568B",
        "Hinge pin: 4711",
        "Relay pin: GPIO17",
        "Code: 4711",
        "Guest pass: ask Robin",
        "Guest pass: Robin",
        "Guest pass: at reception",
        "Cameras pass: none",
        "Password: safe, envelope 3",
        "Password: KeePass, VLAN 20",
    ] {
        assert_eq!(secrets(line, Care::Strict), [], "{line}");
    }
}

#[test]
fn a_setting_can_have_a_word_after_pass_and_an_ordinary_value() {
    for name in
        ["TEST_PASS", "cable_pass", "TEST_PASS_ALT", "QA_PIN1", "KEY_VALUE", "NEXT_SECRET", "PWD_COPY"]
    {
        assert!(is_secret_name(name), "{name}");
        for sign in ["=", ": ", " = ", " : "] {
            for word in ["secret", "x", "Rose", "藤"] {
                let line = format!("{name}{sign}{word}");
                assert_eq!(left(&line, Care::Strict), "", "{line}");
            }
        }
    }
    // When a PIN runs into an earlier number, only the PIN belongs to the cut.
    assert_eq!(left("8pin: 4711", Care::Plain), "8pin: 4711");
    assert_eq!(left("8pin: 4711", Care::Strict), "8");
    for text in ["--test-pass=Zq7mark", "Lobby pass: Zq7mark", "SIM2pin: 4711", "Change TEST_PASS: Zq7mark"] {
        assert!(!holds(&left(text, Care::Strict)), "{text}");
    }
    for text in ["8pin", "24-pin plug", "Password: in the safe", "Password: 薔薇 is a flower"] {
        assert_eq!(left(text, Care::Strict), text);
    }
}

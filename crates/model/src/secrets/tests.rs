use std::time::{Duration, Instant};

use super::*;
use crate::{Device, DeviceType, Document, Editor};

/// The samples have a mark in the middle of what other programs would take for a real one.
fn real(text: &str) -> String {
    text.replace('¦', "")
}

fn samples(name: &str) -> String {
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
        "admin / Zq7mark",
        "login admin Zq7mark",
        "user pi, Zq7mark",
        "Wi-Fi: Home / Zq7mark",
        "pin 4711",
        "PIN code: 4711",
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
    // The first is the mark in a word before it, and a certificate is there to be shown.
    assert_eq!(passes.len(), 3, "{passes:#?}");
    assert!(passes[0].starts_with("data: Zq7mark") && passes[1].contains("CERTIFICATE"));
    assert!(passes[2].contains("password <strong>zebrafinch"));
}

#[test]
fn what_people_write_about_passwords_is_none() {
    let all = samples("ordinary");
    assert!(all.lines().count() > 380);
    for care in [Care::Plain, Care::Strict] {
        for line in all.lines() {
            assert_eq!(secrets(line, care), [], "{care:?}: {line}");
        }
        // Neither do they together, as a note of several hundred lines.
        assert_eq!(secrets(&all, care).len(), 0, "{care:?}");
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

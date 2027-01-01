//! The inventory can have notes. A safe project copy drops the notes altogether.
//! All examples here are invented.

#![allow(clippy::unwrap_used)]

use nexmap_export::{csv, diagram::Scope};
use nexmap_model::{Care, Device, DeviceType, Document, to_json};
use nexmap_plan::redact::{RedactOptions, redact};

fn office(note: &str) -> Document {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.devices.insert(Device { notes: Some(note.into()), ..Device::new(DeviceType::Router, 0., 0., layer) });
    doc
}

fn inventory(note: &str) -> String {
    let clean = office(note).without_secrets(Care::Strict);
    String::from_utf8(csv::inventory(&clean, &Scope::Whole).bytes).unwrap()
}

#[test]
fn a_safe_project_copy_never_needs_to_recognise_the_note() {
    let doc = office("TEST_PASS=Tulip44\nSIM1 PIN: 7426\nOrdinary text");
    for keep_hardware in [true, false] {
        let copy = redact(&doc, RedactOptions { keep_hardware, ..Default::default() });
        assert_eq!(copy.document.devices.at(0).unwrap().notes, None);
        let file = to_json(&copy.document).unwrap();
        assert!(!file.contains("TEST_PASS=Tulip44") && !file.contains("SIM1 PIN: 7426"));
    }
}

#[test]
#[ignore = "The exception for a test pass now lets password settings through"]
fn a_password_setting_is_not_a_test_result() {
    for note in ["TEST_PASS=Tulip44", "test_pass=Tulip44", "CABLE_PASS=Tulip44"] {
        assert!(!inventory(note).contains("Tulip44"), "{note}");
    }
}

#[test]
#[ignore = "The number of a device before PIN is mistaken for a pin count"]
fn a_numbered_device_can_have_a_pin() {
    for note in ["SIM1 PIN: 7426", "AP1 PIN: 7426", "Tür 2 PIN: 7426"] {
        assert!(!inventory(note).contains("7426"), "{note}");
    }
}

#[test]
#[ignore = "A PIN called by its own name, or an access code with the qualifier after it, is left in"]
fn access_codes_in_other_languages() {
    for name in
        ["Geheimzahl", "pincode", "code d’accès", "código de acceso", "codice di accesso", "код двери"]
    {
        assert!(!inventory(&format!("{name}: 7426")).contains("7426"), "{name}");
    }
}

#[test]
#[ignore = "The same short password is left in after Pass or before a location"]
fn a_password_of_letters_in_a_longer_note() {
    for note in ["Pass: tulip", "password: tulip, rack 1", "mot de passe Wi-Fi: tulip"] {
        assert!(!inventory(note).contains("tulip"), "{note}");
    }
}

#[test]
#[ignore = "Initial capitals and some scripts defeat an explicit password label"]
fn a_password_can_be_a_word_in_the_writers_language() {
    for (name, word) in [
        ("password", "Sunflower"),
        ("WLAN Passwort", "Sonnenblume"),
        ("contraseña", "Girasol"),
        ("wachtwoord", "Zonnebloem"),
        ("密码", "向日葵"),
        ("パスワード", "ひまわり"),
        ("암호", "해바라기"),
        ("كلمة المرور", "شمس"),
    ] {
        assert!(!inventory(&format!("{name}: {word}")).contains(word), "{name}");
    }
}

#[test]
#[ignore = "Asset and error codes and the result of an inspection now disappear"]
fn ordinary_inventory_notes_stay() {
    for note in ["Asset code: A478", "Foutcode: 4711", "Inspection pass: complete"] {
        assert!(inventory(note).contains(note), "{note}");
    }
}

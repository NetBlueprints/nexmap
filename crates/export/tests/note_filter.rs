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
fn a_password_setting_is_not_a_test_result() {
    for note in ["TEST_PASS=Tulip44", "test_pass=Tulip44", "CABLE_PASS=Tulip44"] {
        assert!(!inventory(note).contains("Tulip44"), "{note}");
    }
}

#[test]
fn a_numbered_device_can_have_a_pin() {
    for note in ["SIM1 PIN: 7426", "AP1 PIN: 7426", "Tür 2 PIN: 7426"] {
        assert!(!inventory(note).contains("7426"), "{note}");
    }
}

#[test]
fn access_codes_in_other_languages() {
    for name in
        ["Geheimzahl", "pincode", "code d’accès", "código de acceso", "codice di accesso", "код двери"]
    {
        assert!(!inventory(&format!("{name}: 7426")).contains("7426"), "{name}");
    }
}

#[test]
fn a_password_of_letters_in_a_longer_note() {
    for note in ["Pass: tulip", "password: tulip, rack 1", "mot de passe Wi-Fi: tulip"] {
        assert!(!inventory(note).contains("tulip"), "{note}");
    }
}

#[test]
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
fn ordinary_inventory_notes_stay() {
    for note in [
        "Asset code: A478",
        "Foutcode: 4711",
        "Inspection pass: complete",
        "QA pass: complete",
        "Visitor pass: 5274",
        "Atticbus pass: robin",
    ] {
        assert!(inventory(note).contains(note), "{note}");
    }
}

#[test]
fn settings_and_passwords_in_the_inventory() {
    let cases = [
        ("INSPECTION_PASS: Lilac", "Lilac"),
        ("VISITOR_PASS=licht", "licht"),
        ("bus_pass_backup: viooltje", "viooltje"),
        ("CABLE-PASS=Maple", "Maple"),
        ("testPass=Jasmine", "Jasmine"),
        ("PUMP_PIN_2=7381", "7381"),
        ("QA_PWD_NEXT: IrIs", "IrIs"),
        ("PRODUCT_KEY=Apricot", "Apricot"),
        ("SECRET_NAME: Orchid", "Orchid"),
        ("PASSWORD_TEST=Spruce", "Spruce"),
        ("PASS=藤", "藤"),
        ("KEY=茉莉", "茉莉"),
        ("Rack 3 PIN: 6275", "6275"),
        ("12 pin: 8164", "8164"),
        ("SIM7-PIN: 4285", "4285"),
        ("Téléphone 4 PIN: 8223", "8223"),
        ("Geheimzahl Tor: 6523", "6523"),
        ("Zutrittscode: 6534", "6534"),
        ("Pincode voordeur: 3976", "3976"),
        ("Toegangscode hal: 7381", "7381"),
        ("Code d'accès garage: 7935", "7935"),
        ("Code de la porte: 7652", "7652"),
        ("Code PIN: 5294", "5294"),
        ("Código de acceso patio: 8592", "8592"),
        ("Codigo de puerta: 6328", "6328"),
        ("Codice di accesso ingresso: 6925", "6925"),
        ("Codice della porta: 6285", "6285"),
        ("Código de acesso: 4276", "4276"),
        ("Код доступа: 8357", "8357"),
        ("Код двери склада: 4732", "4732"),
        ("password: POPPY", "POPPY"),
        ("Password: Elm, rack 7", "Elm"),
        ("Password: Acorn; spare", "Acorn"),
        ("password: lilac, shelf 4", "lilac"),
        ("Pass: daisy", "daisy"),
        ("Passwort Gäste: Flieder", "Flieder"),
        ("Kennwort: Mohn", "Mohn"),
        ("Wachtwoord: Lelie", "Lelie"),
        ("Mot de passe invité: Rose", "Rose"),
        ("contraseña: Lirio; planta 3", "Lirio"),
        ("Senha: Cravo", "Cravo"),
        ("Hasło: Malwa", "Malwa"),
        ("Пароль: Сирень", "Сирень"),
        ("密碼：紫藤", "紫藤"),
        ("パスワード：あさがお", "あさがお"),
        ("비밀번호: 장미", "장미"),
        ("كلمة السر: زهرة", "زهرة"),
        ("password: 菊", "菊"),
        ("पासवर्ड: कमल", "कमल"),
    ];
    let missed: Vec<_> = cases.iter().filter(|(line, value)| inventory(line).contains(value)).collect();
    assert!(missed.is_empty(), "{} of {} missed: {missed:?}", missed.len(), cases.len());
}

#[test]
fn labels_on_gear_and_sentences_in_the_inventory() {
    let cases = [
        "24 pin",
        "12-pin plug",
        "Test pass: complete",
        "Cable pass: fitted",
        "Inspection pass: clear",
        "QA pass: complete",
        "Visitor pass: issued",
        "Inventory code: D872",
        "Fault code: 7296",
        "Article code: T427",
        "Country code: 0044",
        "Colour code: B241",
        "Inventarcode: D852",
        "Artikelcode: T472",
        "Farbcode: 2861",
        "Inventariscode: 6743",
        "Storingscode: 5248",
        "Landcode: 0031",
        "Kleurcode: 7621",
        "Code postal: 87214",
        "Code d’erreur: 7941",
        "Code produit: A438",
        "Código de inventario: A423",
        "Código de error: 2489",
        "Código postal: 56009",
        "Codice articolo: T612",
        "Codice di errore: 6273",
        "Код ошибки: 2517",
        "Password: Fern knows it",
        "password: in the blue binder",
        "Passwort: im Schrank",
        "Mot de passe: dans le coffre",
        "Wachtwoord: in de kast",
        "Contraseña: en el cajón",
        "密码： 放在 保险柜里",
    ];
    let held: Vec<_> = cases.iter().filter(|line| !inventory(line).contains(**line)).collect();
    assert!(held.is_empty(), "{} of {} held: {held:?}", held.len(), cases.len());
}

#[test]
fn a_location_after_a_password_is_still_useful() {
    let note = "Upper shelf\npassword: Daffodil, rack 6\nQA pass: complete";
    let file = inventory(note);
    assert!(!file.contains("Daffodil"));
    for kept in ["Upper shelf", "rack 6", "QA pass: complete"] {
        assert!(file.contains(kept), "{kept}");
    }
}

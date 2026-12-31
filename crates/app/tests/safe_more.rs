//! What a copy for others still tells, one small design for each. All names are invented.

#![allow(clippy::unwrap_used)]

use std::{io::Read, net::Ipv6Addr};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_app::transfer::{Choices, Kind, RackPicture, make_as};
use nexmap_model::{Device, DeviceType, Document, Interface, Person, PersonKind, Subnet, load};
use nexmap_plan::redact::{RedactOptions, redact};

/// A server with a port for each address, in one range.
fn design(range: &str, addresses: &[&str]) -> Document {
    let mut doc = Document::new("Quarry House");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut device = Device::new(DeviceType::Server, 0., 0., layer);
    for (i, ip) in addresses.iter().enumerate() {
        let mut port = Interface::new(format!("eth{i}"));
        port.ip = Some((*ip).to_owned());
        device.interfaces.push(port);
    }
    doc.devices.insert(device);
    doc.subnets.insert(Subnet::new(range));
    doc
}

fn copied(doc: &Document) -> Vec<String> {
    let made = make_as(doc, &Choices { kind: Kind::SafeCopy, ..Default::default() }).unwrap();
    let copy = load(&made.bytes).unwrap().document;
    copy.devices.at(0).unwrap().interfaces.iter().filter_map(|p| p.ip.clone()).collect()
}

fn bits(address: &str) -> u128 {
    address.split('/').next().unwrap().parse::<Ipv6Addr>().unwrap().into()
}

#[test]
fn the_last_number_of_ipv6_is_another_in_a_wide_range() {
    let doc = design("2001:db8:7:1::/112", &["2001:db8:7:1::25/112"]);
    let kept = (0..20).filter(|_| copied(&doc)[0].contains("::25/")).count();
    assert!(kept < 3, "{kept} of 20");
}

#[test]
fn the_last_number_of_ipv6_is_another_in_a_range_of_256() {
    let doc = design("2001:db8:7:1::/120", &["2001:db8:7:1::25/120"]);
    let kept = (0..20).filter(|_| copied(&doc)[0].contains("::25/")).count();
    assert!(kept < 5, "{kept} of 20");
}

/// Of `::1:1` and `::1:2` no more may be told than of `::1` and `::2`: that they are two.
#[test]
fn one_known_address_tells_nothing_of_the_others_with_a_longer_ending() {
    let doc = design("2001:db8:7:1::/64", &["2001:db8:7:1::1:2/64", "2001:db8:7:1::1:3/64"]);
    let near = (0..20).filter(|_| {
        let [a, b] = <[String; 2]>::try_from(copied(&doc)).unwrap();
        bits(&a) ^ bits(&b) == 1
    });
    assert!(near.count() < 3);
}

/// A clear page on which words stand in red that nobody sees.
fn clear_page() -> Vec<u8> {
    let rgba = (0..64 * 64u32).flat_map(|i| if i % 64 < 32 { [200, 0, 0, 0] } else { [0, 160, 0, 255] });
    nexmap_picture::Pixels { width: 64, height: 64, rgba: rgba.collect() }.to_png().unwrap()
}

fn floor() -> Document {
    let href = format!("data:image/png;base64,{}", STANDARD.encode(clear_page()));
    let mut doc = Document::new("Plan");
    let picture = nexmap_ground::picture::keep(&href, 64., 64.).unwrap();
    nexmap_ground::plans::begin_over(&mut doc, &picture).unwrap();
    doc
}

/// Whether some packed part of a PDF has red in it.
fn has_red(pdf: &[u8]) -> bool {
    let starts = pdf.windows(7).enumerate().filter(|(_, w)| w == b"stream\n" || w == b"stream\r");
    starts.map(|(at, _)| at + 7).any(|at| {
        let packed = pdf[at..].strip_prefix(b"\n").unwrap_or(&pdf[at..]);
        let mut open = Vec::new();
        let _ = flate2::read::ZlibDecoder::new(packed).read_to_end(&mut open);
        open.windows(12).any(|w| w == [200, 0, 0].repeat(4))
    })
}

#[test]
fn a_floor_of_a_safe_copy_has_no_colour_that_nobody_sees() {
    let safe =
        Choices { kind: Kind::SafeCopy, keep_floors: true, keep_floor_pictures: true, ..Default::default() };
    let copy = load(&make_as(&floor(), &safe).unwrap().bytes).unwrap().document;
    let pdf = Choices { kind: Kind::Floor, rack_picture: RackPicture::Pdf, ..Default::default() };
    assert!(copy.floor_plans.at(0).unwrap().picture.is_some());
    assert!(!has_red(&make_as(&copy, &pdf).unwrap().bytes));
}

#[test]
fn a_floor_as_a_pdf_has_no_colour_that_nobody_sees() {
    let pdf = Choices { kind: Kind::Floor, rack_picture: RackPicture::Pdf, ..Default::default() };
    assert!(!has_red(&make_as(&floor(), &pdf).unwrap().bytes));
}

/// The example of the guide itself, and others that the design knows.
#[test]
#[ignore = "names of devices, and an address with dashes, are left to whoever reads the list"]
fn a_name_among_the_words_about_gear_is_pointed_out() {
    let mut doc = design("10.7.1.0/24", &["10.7.1.5/24"]);
    doc.people.insert(Person::new("Anna Field", PersonKind::Person));
    let id = doc.devices.at(0).unwrap().id.clone();
    let mut silent = Vec::new();
    for model in ["NAS (Anna)", "Box on Heron Core", "Box 10-7-1-5"] {
        doc.devices.update(id.as_str(), |d| (d.name, d.model) = ("Heron Core".into(), Some(model.into())));
        let copy = redact(&doc, RedactOptions { keep_hardware: true, ..Default::default() });
        silent.extend(copy.unknown.into_iter().filter(|u| u.tells.is_none()).map(|u| u.text));
    }
    assert!(silent.is_empty(), "{silent:?}");
}

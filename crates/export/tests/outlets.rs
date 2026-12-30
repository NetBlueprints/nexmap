//! Wall outlets of a later version, see docs/FORMAT.md.

#[test]
fn the_sheet_does_not_say_that_an_outlet_is_joined_to_nothing() {
    let loaded = nexmap_model::load(include_bytes!("../../rack/tests/outlets.nexmap")).unwrap();
    let sheet = nexmap_export::onesheet::svg(&loaded.document, &Default::default());
    let text = String::from_utf8(sheet.bytes).unwrap();
    assert!(text.contains("CAM-1") && !text.contains("Not joined") && !text.contains("W-101"));
}

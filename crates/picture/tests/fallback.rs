//! Where the program that is started does not answer, pictures are read here all the same.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use nexmap_picture::{process, read};

const DRAWING: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="9" height="9"/></svg>"#;

#[test]
fn a_program_that_is_something_else_costs_nothing_but_a_moment() {
    // This one knows nothing of pictures, and ends with words about its options.
    process::use_program(std::env::current_exe().unwrap());
    let began = Instant::now();
    for _ in 0..20 {
        assert_eq!(read(DRAWING).unwrap().width, 40.);
    }
    assert!(began.elapsed() < Duration::from_secs(8), "{:?}", began.elapsed());
}

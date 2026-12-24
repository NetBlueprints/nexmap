//! Writes the app icon as SVG: `cargo run -p nexmap-art --example app_icon > icon.svg`

fn main() {
    println!("{}", nexmap_art::app_icon_svg(nexmap_art::Theme::Light));
}

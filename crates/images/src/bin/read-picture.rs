//! Reads one picture as the app's own second process does. The tests use it, and it is not
//! part of any package.

#[global_allocator]
static MEMORY: nexmap_picture::limit::Counted = nexmap_picture::limit::Counted;

fn main() {
    if !nexmap_images::worker::answer(std::env::args_os()) {
        eprintln!("usage: read-picture {} < picture", nexmap_images::worker::ASKED);
    }
}

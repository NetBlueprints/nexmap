//! The process that reads pictures, by itself, for tests. In life the app is it. It also tries out
//! the limits on its memory: `--hold` asks for so many megabytes as any program does, and
//! `--hold-uncounted` as a library would that goes round the count.

use nexmap_picture::{limit, process};

#[global_allocator]
static MEMORY: limit::Counted = limit::Counted;

fn main() {
    if process::answer(std::env::args_os()) {
        return;
    }
    let mut arguments = std::env::args().skip(1);
    let (Some(how), Some(limit), Some(wanted)) = (
        arguments.next(),
        arguments.next().and_then(|n| n.parse::<u64>().ok()),
        arguments.next().and_then(|n| n.parse::<usize>().ok()),
    ) else {
        eprintln!("usage: read-pictures --hold|--hold-uncounted <limit in MB> <MB>");
        std::process::exit(2);
    };
    limit::this_process(limit << 20);
    let pieces: Vec<Option<Vec<u8>>> = (0..wanted)
        .map(|_| if how == "--hold" { Some(vec![1; 1 << 20]) } else { uncounted(1 << 20) })
        .collect();
    let held = pieces.iter().flatten().count();
    println!("{held}");
}

fn uncounted(bytes: usize) -> Option<Vec<u8>> {
    use std::alloc::{GlobalAlloc as _, Layout, System};
    let layout = Layout::array::<u8>(bytes).ok()?;
    #[expect(unsafe_code, reason = "this goes round the count on purpose")]
    // SAFETY: the size is not zero, and what is given is checked and then filled within it. It is
    // given back by nobody, as the process ends at once.
    unsafe {
        let piece = System.alloc(layout);
        if piece.is_null() {
            return None;
        }
        piece.write_bytes(1, bytes);
    }
    Some(Vec::new())
}

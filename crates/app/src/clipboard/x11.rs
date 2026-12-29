//! Asks for the text on the clipboard of X11, over a connection of its own.

use std::{
    thread::sleep,
    time::{Duration, Instant},
};

use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    errors::ReplyOrIdError,
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, GetPropertyReply, Property, Window,
            WindowClass,
        },
    },
    rust_connection::RustConnection,
};

/// How long a program may take to send the next part. The window waits for it.
const PATIENCE: Duration = Duration::from_secs(1);
/// More than anything here reads.
const MOST: usize = 64 << 20;

pub(super) fn text() -> Option<String> {
    let found = Asker::new().and_then(|asker| asker.text());
    found.inspect_err(|error| eprintln!("nexmap: the clipboard could not be read: {error}")).ok()?
}

struct Asker {
    server: RustConnection,
    window: Window,
    clipboard: Atom,
    /// Where the answer is put.
    answer: Atom,
    /// Says that the answer comes in parts.
    parts: Atom,
}

impl Asker {
    fn new() -> Result<Self, ReplyOrIdError> {
        let (server, screen) =
            x11rb::connect(None).map_err(|_| x11rb::errors::ConnectionError::UnknownError)?;
        let root = server.setup().roots[screen].root;
        let window = server.generate_id()?;
        let hears = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        server.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &hears)?;
        let atom = |name: &str| atom(&server, name);
        let (clipboard, answer, parts) = (atom("CLIPBOARD")?, atom("NEXMAP_CLIPBOARD")?, atom("INCR")?);
        Ok(Self { server, window, clipboard, answer, parts })
    }

    fn text(&self) -> Result<Option<String>, ReplyOrIdError> {
        let offered = self.ask(atom(&self.server, "TARGETS")?)?.unwrap_or_default();
        let offers = |kind: Atom| offered.as_chunks().0.contains(&kind.to_ne_bytes());
        for name in ["UTF8_STRING", "text/plain;charset=utf-8"] {
            let kind = atom(&self.server, name)?;
            if offers(kind) {
                return Ok(self.ask(kind)?.and_then(|bytes| String::from_utf8(bytes).ok()));
            }
        }
        // The old kind is Latin-1, where every byte is the letter of its number.
        let old = AtomEnum::STRING.into();
        let bytes = if offers(old) { self.ask(old)? } else { None };
        Ok(bytes.map(|bytes| bytes.into_iter().map(char::from).collect()))
    }

    /// The clipboard as one of the kinds it is offered in. `None` when nothing comes.
    fn ask(&self, kind: Atom) -> Result<Option<Vec<u8>>, ReplyOrIdError> {
        self.server.delete_property(self.window, self.answer)?;
        self.server.convert_selection(self.window, self.clipboard, kind, self.answer, CURRENT_TIME)?;
        let answered = self.wait(|event| match event {
            Event::SelectionNotify(event) => Some(event.property != x11rb::NONE),
            _ => None,
        })?;
        if answered != Some(true) {
            return Ok(None);
        }
        let whole = self.take()?;
        if whole.type_ != self.parts {
            return Ok(Some(whole.value));
        }
        let mut all = Vec::new();
        loop {
            let comes = self.wait(|event| match event {
                Event::PropertyNotify(event) => {
                    (event.atom == self.answer && event.state == Property::NEW_VALUE).then_some(())
                }
                _ => None,
            })?;
            let part = self.take()?.value;
            all.extend_from_slice(&part);
            if comes.is_none() || all.len() > MOST {
                return Ok(None);
            }
            if part.is_empty() {
                return Ok(Some(all));
            }
        }
    }

    /// Reads the answer and deletes it, which asks for the next part.
    fn take(&self) -> Result<GetPropertyReply, ReplyOrIdError> {
        let all = u32::MAX / 4;
        Ok(self.server.get_property(true, self.window, self.answer, AtomEnum::ANY, 0, all)?.reply()?)
    }

    fn wait<T>(&self, wanted: impl Fn(Event) -> Option<T>) -> Result<Option<T>, ReplyOrIdError> {
        self.server.flush()?;
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            match self.server.poll_for_event()? {
                Some(event) => {
                    if let Some(found) = wanted(event) {
                        return Ok(Some(found));
                    }
                }
                None => sleep(Duration::from_millis(1)),
            }
        }
        Ok(None)
    }
}

fn atom(server: &RustConnection, name: &str) -> Result<Atom, ReplyOrIdError> {
    Ok(server.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

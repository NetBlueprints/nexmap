//! A first look over a thing that is about to be searched. Most have nothing but short words,
//! numbers and the ids of others in them: these are known at a glance, and a big file has a
//! hundred thousand of them. Whatever is not known for sure goes on to the whole search.

use std::fmt;

use serde::ser::{self, Impossible, Serialize, Serializer};

use super::{
    is_mark,
    names::{self, is_odd},
};
use crate::load::is_reference;

/// Whether there is surely nothing in any text of it that looks like a password.
pub(super) fn is_quiet<T: Serialize + ?Sized>(own: &T) -> bool {
    own.serialize(Glance("")).is_ok()
}

/// Fields that name another thing: those that a big file has most of.
const REFERENCES: &[&str] = &[
    "id",
    "layerId",
    "sourceId",
    "targetId",
    "sourceIfaceId",
    "targetIfaceId",
    "deviceId",
    "partId",
    "throughTo",
];
/// Fields whose name announces no secret, and in which nobody writes about one.
const PLAIN: &[&str] = &[
    "name",
    "type",
    "kind",
    "mode",
    "speed",
    "side",
    "label",
    "sourceInterface",
    "targetInterface",
    "managementIp",
    "ip",
    "cidr",
    "color",
    "style",
    "routing",
    "medium",
    "status",
    "inferred",
];

/// Whether the search finds nothing in this text, however closely it looks. It may say no for one
/// that is harmless, and never yes for one that is not. Each `false` is there for a rule of the
/// search: whoever adds a rule looks here as well, and a test holds the two together.
pub(super) fn says_nothing(text: &str) -> bool {
    // Letters, figures and the few signs that names, addresses and sentences have.
    let is_plain =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | ',' | '/' | '-' | '_' | '↔');
    if !text.chars().all(is_plain) {
        // An address of a card, or one with its port.
        return text.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b':' | b'/'));
    }
    // Without a word that announces one, only what speaks for itself is left.
    let is_calm =
        |w: &str| is_plain_word(w) && names::account(w.trim_matches(is_mark)) != Some(names::Account::Verb);
    !names::may_announce(text) && text.split(' ').all(is_calm) && !names::is_config(text)
}

fn is_plain_word(word: &str) -> bool {
    let word = word.trim_start_matches(['.', ',']);
    let bytes = word.as_bytes();
    let (Some(first), slash) = (bytes.first(), bytes.iter().position(|c| *c == b'/')) else { return true };
    // A form that speaks for itself is long, has no stroke, and has capitals, figures or signs.
    // One may stand at the end of what is before it, also behind a stroke.
    let is_figure = |p: &[u8]| p.iter().all(|c| c.is_ascii_digit() || *c == b'.');
    let is_short = bytes.len() < 12
        || slash.is_some() && word.split('/').all(|p| p.len() < 12 || is_figure(p.as_bytes()));
    let is_said = || bytes.iter().all(|c| c.is_ascii_lowercase() || matches!(c, b'.' | b','));
    // An option of a command, and "admin/x", but not "Gi1/0/12"
    let is_pair = slash.is_some_and(|at| !bytes[..at].iter().any(u8::is_ascii_digit));
    // "3admin/x"
    let is_sign_in = word.rmatch_indices('/').any(|(at, _)| names::account_ends(&word[..at]));
    *first != b'-' && !is_pair && !is_sign_in && (is_short || is_said())
}

/// It stops at the first text that needs a closer look. It holds the name of the field.
struct Glance<'a>(&'a str);

/// There is something to look at.
#[derive(Debug)]
struct Look;

impl fmt::Display for Look {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("something to look at")
    }
}

impl std::error::Error for Look {}

impl ser::Error for Look {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}

type Seen = Result<(), Look>;

macro_rules! nothing {
    ($($name:ident $of:ty),*) => { $(fn $name(self, _: $of) -> Seen { Ok(()) })* };
}

impl<'a> Serializer for Glance<'a> {
    type Ok = ();
    type Error = Look;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Impossible<(), Look>;
    type SerializeTupleVariant = Impossible<(), Look>;
    type SerializeMap = Entries;
    type SerializeStruct = Self;
    type SerializeStructVariant = Impossible<(), Look>;

    nothing!(serialize_bool bool, serialize_i8 i8, serialize_i16 i16, serialize_i32 i32,
        serialize_i64 i64, serialize_u8 u8, serialize_u16 u16, serialize_u32 u32, serialize_u64 u64,
        serialize_f32 f32, serialize_f64 f64);

    fn serialize_str(self, text: &str) -> Seen {
        let good = REFERENCES.contains(&self.0)
            || says_nothing(text) && (PLAIN.contains(&self.0) || !is_odd(text))
            || is_reference(self.0);
        if good { Ok(()) } else { Err(Look) }
    }

    fn serialize_char(self, _: char) -> Seen {
        Err(Look)
    }

    fn serialize_bytes(self, _: &[u8]) -> Seen {
        Err(Look)
    }

    fn serialize_none(self) -> Seen {
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Seen {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Seen {
        Ok(())
    }

    fn serialize_unit_struct(self, _: &'static str) -> Seen {
        Ok(())
    }

    fn serialize_unit_variant(self, _: &'static str, _: u32, name: &'static str) -> Seen {
        self.serialize_str(name)
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Seen {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Seen {
        Err(Look)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Look> {
        // Its parts are read as one.
        if self.0 == "blocks" { Err(Look) } else { Ok(self) }
    }

    fn serialize_tuple(self, _: usize) -> Result<Self, Look> {
        self.serialize_seq(None)
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self::SerializeTupleStruct, Look> {
        Err(Look)
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Look> {
        Err(Look)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Entries, Look> {
        Ok(Entries(String::new()))
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Look> {
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Look> {
        Err(Look)
    }
}

impl ser::SerializeSeq for Glance<'_> {
    type Ok = ();
    type Error = Look;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Seen {
        value.serialize(Glance(self.0))
    }

    fn end(self) -> Seen {
        Ok(())
    }
}

impl ser::SerializeTuple for Glance<'_> {
    type Ok = ();
    type Error = Look;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Seen {
        value.serialize(Glance(self.0))
    }

    fn end(self) -> Seen {
        Ok(())
    }
}

impl ser::SerializeStruct for Glance<'_> {
    type Ok = ();
    type Error = Look;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, name: &'static str, value: &T) -> Seen {
        value.serialize(Glance(name))
    }

    fn end(self) -> Seen {
        Ok(())
    }
}

/// The entries of a map, with the name of the one that comes next.
struct Entries(String);

impl ser::SerializeMap for Entries {
    type Ok = ();
    type Error = Look;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Seen {
        self.0.clear();
        match serde_json::to_value(key) {
            Ok(serde_json::Value::String(name)) => self.0 = name,
            _ => return Err(Look),
        }
        Ok(())
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Seen {
        value.serialize(Glance(&self.0))
    }

    fn end(self) -> Seen {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::secrets::{Care, design, is_secret_name, search, tests::samples};

    #[test]
    fn the_fields_are_what_the_lists_say() {
        assert!(REFERENCES.iter().all(|n| is_reference(n)));
        assert!(PLAIN.iter().all(|n| !is_secret_name(n) && !design::is_free(n) && *n != "blocks"));
    }

    /// Whatever is passed at a glance has nothing in it for the whole search either, in a text by
    /// itself and in any field of a thing with any name.
    #[test]
    fn a_glance_passes_nothing_that_the_search_finds() {
        let all = ["lines", "blocks", "ordinary"].map(samples).join("\n");
        let mut words: Vec<&str> = all.split_whitespace().collect();
        words.sort_unstable();
        words.dedup();
        let more = "core Gi1/0/12 host-4000 10.0.12.1/24 443 48 ports 4711 a1b2 Kx7Qm2 AKIA¦0123456789ABCDEF \
                    abcdefghijklm Ab3dEf6hIj9kLm2 pw -p -u -a -- --password admin root/x7k9 login user Kx7-Qm2x / mysql \
                    enable set user key onepw Sparesnmp-server Oldenable Miausername 4key monkey Atticadmin 3admin/Zq7mark zebrafinchUplink: Atticlogin md5 aws is for of the . , ↔ → 2c RoBiNsOn wpa2 community snmp-server";
        let more = more.replace('¦', "");
        words.extend(more.split_whitespace());
        let joins = [" ", " ", " ", "-", "_", "/", ".", ", ", ":", ": ", "=", "\t", "\n"];
        let names = ["name", "notes", "model", "role", "ip", "speed", "id", "label", "dbPassword", "type"];
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut roll = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let (mut quiet, mut calm, mut found) = (0, 0, 0);
        let mut check = |text: &str| {
            let hits = [Care::Strict, Care::Plain].map(|care| search(text, care).len());
            found += usize::from(hits != [0, 0]);
            if says_nothing(text) {
                quiet += 1;
                assert_eq!(hits, [0, 0], "{text:?}");
            }
        };
        for line in all.lines().chain(all.split("%%\n")) {
            check(line);
            line.split_whitespace().for_each(&mut check);
        }
        for _ in 0..12_000 {
            // Few of the samples are quiet, so most are made of the plain ones.
            let from = if roll(3) == 0 { 0 } else { words.len() - 60 };
            let mut text = String::new();
            for n in 0..1 + roll(5) {
                if n > 0 {
                    text.push_str(joins[roll(joins.len())]);
                }
                text.push_str(words[from + roll(words.len() - from)]);
            }
            check(&text);
            let word = words[from + roll(words.len() - from)];
            let thing: Value = json!({
                "name": word,
                (names[roll(names.len())]): text,
                "parts": [{ (names[roll(names.len())]): word, "name": "a" }],
            });
            if is_quiet(&thing) {
                calm += 1;
                for care in [Care::Strict, Care::Plain] {
                    assert_eq!(design::search_in(&thing, care), [], "{thing}");
                }
            }
        }
        assert!(quiet > 2_000 && calm > 1_000 && found > 2_000, "{quiet} {calm} {found}");
    }
}

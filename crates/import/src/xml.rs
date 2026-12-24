//! XML from untrusted files, as a plain tree.
//!
//! `quick-xml` never expands entities or fetches anything. On top of that a file
//! that declares entities is refused, nesting and element counts are capped, and
//! parts the caller has no use for are skipped without being built.

use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};

use crate::{ImportError, limits, text::clip};

/// Attributes kept from one element.
const MAX_ATTRIBUTES: usize = 64;
/// Characters kept from one attribute, and from the text of one element.
const MAX_VALUE: usize = 4_000;
const MAX_TEXT_BYTES: usize = 16_000;

#[derive(Debug, Default)]
pub(crate) struct Node {
    /// Without its namespace prefix.
    pub name: Box<str>,
    /// With their prefixes, as in `r:id`.
    attributes: Vec<(Box<str>, Box<str>)>,
    pub children: Vec<Node>,
    /// Text directly inside this element.
    pub text: String,
}

/// What to do with an element as it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visit {
    Keep,
    /// Drop it and everything inside.
    Skip,
    /// Drop the tags and read what is inside as part of the parent.
    Inline,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(key, _)| **key == *name).map(|(_, value)| &**value)
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children_named(name).next()
    }

    pub fn children_named<'a>(&'a self, name: &str) -> impl DoubleEndedIterator<Item = &'a Node> {
        self.children.iter().filter(move |c| *c.name == *name)
    }

    /// Everything below this element, in document order.
    pub fn descendants(&self) -> Descendants<'_> {
        Descendants { stack: self.children.iter().rev().collect() }
    }

    pub fn descendants_named<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a Node> {
        self.descendants().filter(move |n| *n.name == *name)
    }

    /// The text of this element and everything inside it.
    pub fn full_text(&self) -> String {
        let mut out = self.text.trim().to_owned();
        for node in self.descendants() {
            let text = node.text.trim();
            if !text.is_empty() && out.len() < MAX_TEXT_BYTES {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(text);
            }
        }
        out
    }
}

pub(crate) struct Descendants<'a> {
    stack: Vec<&'a Node>,
}

impl<'a> Iterator for Descendants<'a> {
    type Item = &'a Node;

    fn next(&mut self) -> Option<&'a Node> {
        let node = self.stack.pop()?;
        self.stack.extend(node.children.iter().rev());
        Some(node)
    }
}

/// Reads `xml` into its root element, asking `visit` about each element.
pub(crate) fn parse(xml: &str, visit: impl Fn(&Node) -> Visit) -> Result<Node, ImportError> {
    parse_limited(xml, visit, limits::MAX_XML_DEPTH, limits::MAX_XML_NODES)
}

fn parse_limited(
    xml: &str,
    visit: impl Fn(&Node) -> Visit,
    max_depth: usize,
    max_nodes: usize,
) -> Result<Node, ImportError> {
    let mut reader = Reader::from_str(xml);
    // "A & B" is common in hand-made files and harmless.
    reader.config_mut().allow_dangling_amp = true;

    let mut stack = vec![Node::default()];
    /// How each open element is being read; elements inside a skipped one are only counted.
    struct Open {
        visits: Vec<Visit>,
        skipping: usize,
    }
    let mut open = Open { visits: Vec::new(), skipping: 0 };
    let mut nodes = 0;

    let add_text = |stack: &mut Vec<Node>, open: &Open, text: &str| {
        if open.skipping == 0
            && stack.len() > 1
            && let Some(node) = stack.last_mut()
        {
            let room = MAX_TEXT_BYTES.saturating_sub(node.text.len());
            // Bytes are counted but characters cut, so this may run a little over.
            node.text.push_str(clip(text, room));
        }
    };

    loop {
        let event = reader.read_event().map_err(|_| ImportError::BadXml)?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(tag) | Event::Empty(tag) => {
                if open.skipping > 0 {
                    open.skipping += usize::from(!empty);
                    continue;
                }
                let node = read_tag(&tag);
                match visit(&node) {
                    Visit::Skip => open.skipping = usize::from(!empty),
                    Visit::Inline if empty => {}
                    Visit::Inline => {
                        if open.visits.len() >= max_depth {
                            return Err(ImportError::TooDeep { limit: max_depth });
                        }
                        open.visits.push(Visit::Inline);
                    }
                    Visit::Keep => {
                        nodes += 1;
                        if nodes > max_nodes {
                            return Err(ImportError::TooManyElements { limit: max_nodes });
                        }
                        if empty {
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(node);
                            }
                            continue;
                        }
                        if open.visits.len() >= max_depth {
                            return Err(ImportError::TooDeep { limit: max_depth });
                        }
                        open.visits.push(Visit::Keep);
                        stack.push(node);
                    }
                }
            }
            Event::End(_) if open.skipping > 0 => open.skipping -= 1,
            Event::End(_) => {
                // `quick-xml` has already checked that this closes the right element.
                if open.visits.pop().ok_or(ImportError::BadXml)? == Visit::Keep
                    && let Some(done) = stack.pop()
                {
                    stack.last_mut().ok_or(ImportError::BadXml)?.children.push(done);
                }
            }
            Event::Text(text) => add_text(&mut stack, &open, &text.into_inner()),
            Event::CData(text) => add_text(&mut stack, &open, &text.into_inner()),
            Event::GeneralRef(entity) => {
                let name = entity.into_inner();
                match entity_text(&name) {
                    Some(c) => add_text(&mut stack, &open, c.encode_utf8(&mut [0; 4])),
                    // Never declared anywhere we would look, so keep it as written.
                    None if !name.starts_with('#') => add_text(&mut stack, &open, &format!("&{name};")),
                    None => {}
                }
            }
            // Naming a document type is normal (Nmap does); defining things in it is
            // how entity attacks start. The file it names is never looked at.
            Event::DocType(declaration) if declaration.borrow().into_inner().contains('[') => {
                return Err(ImportError::DocumentType);
            }
            Event::Eof => break,
            Event::DocType(_) | Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
        }
    }
    if open.skipping > 0 || !open.visits.is_empty() {
        return Err(ImportError::BadXml);
    }
    let top = stack.pop().unwrap_or_default();
    top.children.into_iter().next().ok_or(ImportError::BadXml)
}

/// The name of the root element, without reading what is in it.
pub(crate) fn root_name(xml: &str) -> Result<String, ImportError> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(|_| ImportError::BadXml)? {
            Event::Start(tag) | Event::Empty(tag) => return Ok(tag.local_name().as_ref().to_owned()),
            Event::Eof => return Err(ImportError::BadXml),
            _ => {}
        }
    }
}

fn read_tag(tag: &BytesStart<'_>) -> Node {
    let attributes = tag
        .attributes()
        // Looking for repeated names costs quadratic time; the first one wins instead.
        .with_checks(false)
        .take(MAX_ATTRIBUTES)
        .filter_map(Result::ok)
        .map(|a| (a.key.as_ref().into(), decode_entities(&a.value).into()))
        .collect();
    Node { name: tag.local_name().as_ref().into(), attributes, ..Node::default() }
}

/// Replaces the five standard entities and character references, once.
fn decode_entities(raw: &str) -> String {
    let mut rest = clip(raw, MAX_VALUE * 2);
    let mut out = String::with_capacity(rest.len());
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // Real references are short, so a stray "&" is not searched to the end.
        let end = rest.bytes().take(12).position(|b| b == b';');
        match end.map(|end| (end, &rest[1..end])) {
            Some((end, name)) if entity_text(name).is_some() || name.starts_with('#') => {
                out.extend(entity_text(name));
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    clip(&out, MAX_VALUE).to_owned()
}

fn entity_text(name: &str) -> Option<char> {
    let code = match name {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        _ => name.strip_prefix('#')?,
    };
    let code = match code.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => code.parse(),
    };
    char::from_u32(code.ok()?).filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keep(xml: &str) -> Result<Node, ImportError> {
        parse_limited(xml, |_| Visit::Keep, 9, 9)
    }

    #[test]
    fn elements_attributes_and_text_are_read() {
        let root = keep("<?xml version='1.0'?><!DOCTYPE a><!-- hi --><a r:id='1 &lt; 2'><x:b>T&amp;C <![CDATA[<raw>]]> &#x41;</x:b></a>").unwrap();
        assert_eq!(root.attr("r:id"), Some("1 < 2"));
        assert_eq!(root.child("b").unwrap().text, "T&C <raw> A");
    }

    #[test]
    fn unknown_and_unprintable_references_are_harmless() {
        assert_eq!(
            decode_entities("&lt;b&gt; &unknown; &#0; &#x41; &#xD800; a & b"),
            "<b> &unknown;  A  a & b"
        );
        assert_eq!(keep("<a>&unknown; &#0; b & c</a>").unwrap().text, "&unknown;  b & c");
    }

    #[test]
    fn declared_entities_are_refused_so_none_can_be_expanded_or_fetched() {
        let bomb = r#"<!DOCTYPE x [<!ENTITY a SYSTEM "file:///etc/passwd"><!ENTITY b "&a;&a;">]><x>&b;</x>"#;
        assert_eq!(keep(bomb).unwrap_err(), ImportError::DocumentType);
    }

    #[test]
    fn nesting_and_element_counts_are_capped() {
        let deep = parse(&"<a>".repeat(200_000), |_| Visit::Keep).unwrap_err();
        assert_eq!(deep, ImportError::TooDeep { limit: limits::MAX_XML_DEPTH });
        let inline = parse(&"<a>".repeat(200_000), |_| Visit::Inline).unwrap_err();
        assert_eq!(inline, ImportError::TooDeep { limit: limits::MAX_XML_DEPTH });
        let wide = keep(&format!("<a>{}</a>", "<b/>".repeat(100))).unwrap_err();
        assert_eq!(wide, ImportError::TooManyElements { limit: 9 });
    }

    #[test]
    fn a_skipped_part_may_be_as_deep_as_it_likes() {
        let xml = format!("<a><s>{}{}</s><b/></a>", "<x>".repeat(5_000), "</x>".repeat(5_000));
        let visit = |n: &Node| if *n.name == *"s" { Visit::Skip } else { Visit::Keep };
        let root = parse_limited(&xml, visit, 8, 9).unwrap();
        assert_eq!(root.children.iter().map(|c| &*c.name).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn inlined_tags_keep_the_words_around_them_in_order() {
        let visit = |n: &Node| if *n.name == *"f" { Visit::Inline } else { Visit::Keep };
        assert_eq!(parse("<a>rtr-<f i='0'>07</f><f/>-east</a>", visit).unwrap().text, "rtr-07-east");
    }

    #[test]
    fn malformed_xml_is_an_error() {
        for xml in ["<a", "<a><b></a>", "</a>", "<a>", "", "text", "<a><!-- ", "<a b='>"] {
            assert_eq!(keep(xml).unwrap_err(), ImportError::BadXml, "{xml}");
        }
    }
}

//! What is new, on screen.

use std::sync::LazyLock;

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_update::{
    Version,
    notes::{self, Block, Span},
};

use crate::{theme::MONO, ui::eyebrow};

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

/// The headings over what was put right.
const FIXES: [&str; 3] = ["fixed", "fixes", "put right"];

/// One version and what it brought, ready to draw.
#[derive(Clone, Debug)]
pub struct News {
    pub version: SharedString,
    pub blocks: Vec<Block>,
}

impl News {
    pub fn read(version: impl Into<SharedString>, text: &str) -> Self {
        Self { version: version.into(), blocks: notes::read(text) }
    }

    /// The few things that stand before the first heading, where a version has them, and how many
    /// more there are. The rest is under all versions. Those that have none are shown whole.
    pub fn in_short(&self) -> (Self, usize) {
        let is_item = |block: &&Block| matches!(block, Block::Item(_));
        let first = self.blocks.iter().position(|b| matches!(b, Block::Heading(_)));
        let (top, rest) = self.blocks.split_at(first.unwrap_or(self.blocks.len()));
        let more = rest.iter().filter(is_item).count();
        if more == 0 || !top.iter().any(|b| is_item(&b)) {
            return (self.clone(), 0);
        }
        (Self { version: self.version.clone(), blocks: top.to_vec() }, more)
    }

    /// What it brings, and what it puts right.
    pub fn parts(&self) -> [Self; 2] {
        let mut parts = [Vec::new(), Vec::new()];
        let mut at = 0;
        for block in &self.blocks {
            if let Block::Heading(spans) = block {
                let words: String = spans.iter().map(|s| s.text.as_str()).collect();
                let words = words.trim().to_lowercase();
                let plain = FIXES.contains(&words.as_str());
                // Many fixes stand under headings of their own, such as "Fixed in the racks".
                at = usize::from(plain || words.starts_with("fixed "));
                // Its own tab says it already.
                if plain {
                    continue;
                }
            }
            parts[at].push(block.clone());
        }
        // A version that only puts things right has nothing new to turn to first.
        if !parts[1].is_empty() && parts[0].iter().all(|block| matches!(block, Block::Paragraph(_))) {
            let words = std::mem::take(&mut parts[0]);
            parts[1].splice(0..0, words);
        }
        parts.map(|blocks| Self { version: self.version.clone(), blocks })
    }

    /// Whether the version or its notes speak of every word.
    pub fn mentions(&self, words: &[String]) -> bool {
        let mut text = self.version.to_string();
        for block in &self.blocks {
            let (Block::Heading(spans) | Block::Paragraph(spans) | Block::Item(spans)) = block;
            text.push('\n');
            text.extend(spans.iter().map(|s| s.text.to_lowercase()));
        }
        words.iter().all(|w| text.contains(w.as_str()))
    }
}

/// Every version up to this one, newest first.
pub fn all_news() -> &'static [News] {
    static ALL: LazyLock<Vec<News>> = LazyLock::new(|| {
        notes::entries(CHANGELOG).into_iter().map(|e| News::read(e.version, e.text)).collect()
    });
    &ALL
}

/// What came after the version that ran here before, up to this one, newest first. Without
/// a word of that one it is this version alone.
pub fn news_since(before: Option<&Version>, now: &Version) -> Vec<News> {
    let of = |news: &&News| Version::parse(&news.version).ok();
    let known = all_news().iter().filter(|n| of(n).is_some_and(|v| v <= *now));
    match before {
        Some(before) => known.filter(|n| of(n).is_some_and(|v| v > *before)).cloned().collect(),
        None => known.take(1).cloned().collect(),
    }
}

/// The notes of one version.
pub fn draw(news: &News, cx: &App) -> Div {
    div().flex().flex_col().gap_1p5().children(news.blocks.iter().enumerate().map(|(i, block)| {
        let id = ElementId::Name(format!("news-{}-{i}", news.version).into());
        match block {
            Block::Heading(spans) => {
                let text: String = spans.iter().map(|s| s.text.as_str()).collect();
                div().pt_3().pb_0p5().child(eyebrow(text, cx))
            }
            Block::Paragraph(spans) => body(cx).child(line(id, spans, cx)),
            Block::Item(spans) => body(cx)
                .flex()
                .gap_2p5()
                .child(
                    div()
                        .flex_none()
                        .mt(px(9.))
                        .size(px(4.))
                        .rounded_full()
                        .bg(cx.theme().muted_foreground.opacity(0.6)),
                )
                .child(div().flex_1().min_w_0().child(line(id, spans, cx))),
        }
    }))
}

fn body(cx: &App) -> Div {
    div().line_height(relative(1.55)).text_color(cx.theme().foreground.opacity(0.88))
}

fn line(id: ElementId, spans: &[Span], cx: &App) -> AnyElement {
    let mut text = String::new();
    let (mut looks, mut fonts) = (Vec::new(), Vec::new());
    let (mut links, mut urls) = (Vec::new(), Vec::new());
    for span in spans {
        let from = text.len();
        text.push_str(&span.text);
        let range = from..text.len();
        let look = HighlightStyle {
            font_weight: span.bold.then_some(FontWeight::SEMIBOLD),
            background_color: span.code.then(|| cx.theme().muted),
            underline: span
                .link
                .is_some()
                .then(|| UnderlineStyle { thickness: px(1.), ..UnderlineStyle::default() }),
            ..HighlightStyle::default()
        };
        if look != HighlightStyle::default() {
            looks.push((range.clone(), look));
        }
        if span.code {
            fonts.push((range.clone(), MONO.into()));
        }
        if let Some(url) = &span.link {
            links.push(range);
            urls.push(url.clone());
        }
    }
    let styled = StyledText::new(text).with_highlights(looks).with_font_family_overrides(fonts);
    if links.is_empty() {
        return styled.into_any_element();
    }
    InteractiveText::new(id, styled)
        .on_click(links, move |i, _, cx| {
            // Only our own project's pages get this far.
            if let Some(url) = urls.get(i).filter(|url| notes::is_ours(url)) {
                cx.open_url(url);
            }
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use nexmap_update::Version;

    use super::{News, all_news, news_since};

    #[test]
    fn a_version_with_a_few_things_on_top_is_told_by_those() {
        let news = News::read("1.0.0", "Hello.\n\n- A\n- B\n\n### Racks\n\n- C\n\n### Fixed\n\n- D\n");
        let (short, more) = news.in_short();
        assert_eq!((short.blocks.len(), more), (3, 2));
        for whole in ["- A\n- B\n", "Hello.\n\n### Racks\n\n- C\n"] {
            let news = News::read("1.0.0", whole);
            assert_eq!((news.in_short().0.blocks.len(), news.in_short().1), (news.blocks.len(), 0));
        }
        // More than three would be a list again.
        let newest = &all_news()[0];
        let items = newest
            .in_short()
            .0
            .blocks
            .iter()
            .filter(|b| matches!(b, nexmap_update::notes::Block::Item(_)))
            .count();
        assert!(newest.in_short().1 == 0 || items <= 3, "{}", newest.version);
    }

    #[test]
    fn the_app_knows_its_own_news() {
        let news = all_news();
        assert!(
            news.iter().any(|n| n.version == env!("CARGO_PKG_VERSION")),
            "CHANGELOG.md lacks this version"
        );
        let found: Vec<_> = news.iter().filter(|n| n.mentions(&["3d".into(), "cables".into()])).collect();
        assert!(!found.is_empty());
        assert!(!news.iter().any(|n| n.mentions(&["octarine".into()])));
    }

    #[test]
    fn what_was_put_right_stands_apart() {
        let news =
            News::read("1.0.0", "Hello.\n\n### New\n\n- A\n\n### Put right\n\n- B\n- C\n\n### More\n\n- D\n");
        let [new, fixed] = news.parts();
        assert_eq!((new.blocks.len(), fixed.blocks.len()), (5, 2));
        let [_, none] = News::read("1.0.0", "- A\n").parts();
        assert!(none.blocks.is_empty());
    }

    #[test]
    fn a_version_of_fixes_alone_has_one_side() {
        let text = "Safer.\n\n### Fixed\n\n- A\n\n### Fixed in the racks\n\n- B\n";
        let [new, fixed] = News::read("1.0.1", text).parts();
        assert!(new.blocks.is_empty());
        assert_eq!(fixed.blocks.len(), 4, "the words, A, the heading and B");
    }

    #[test]
    fn skipped_versions_are_told_too_and_later_ones_are_not() {
        let since = |before: Option<Version>, now| -> Vec<String> {
            news_since(before.as_ref(), &now).iter().map(|n| n.version.to_string()).collect()
        };
        let v = |minor, patch| Version::new(0, minor, patch);
        assert_eq!(since(Some(v(3, 2)), v(4, 0)), ["0.4.0", "0.3.3"]);
        assert_eq!(since(None, v(4, 0)), ["0.4.0"]);
        assert!(since(Some(v(4, 0)), v(4, 0)).is_empty());
    }

    /// The window after an update has something to say.
    #[test]
    fn this_version_says_what_it_brings() {
        let news = news_since(None, &crate::updates::this_version());
        assert!(news[0].parts().iter().any(|part| !part.blocks.is_empty()));
    }
}

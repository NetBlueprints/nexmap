//! What is new, on screen.

use std::sync::LazyLock;

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_update::notes::{self, Block, Span};

use crate::{theme::MONO, ui::eyebrow};

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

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
    use super::all_news;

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
}

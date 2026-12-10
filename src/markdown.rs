use std::iter::{self, Peekable};

use gpui::{
    AnyElement, App, Div, Font, FontStyle, FontWeight, Hsla, IntoElement, ParentElement,
    RenderOnce, Styled, StyledText, TextRun, TextStyle, UnderlineStyle, Window, div, px, rgb,
};
use pulldown_cmark::{Event, Parser, Tag, TagEnd, TextMergeStream};

use crate::theme::{self, MONO_FONT, Palette};

type Events<'a> = Peekable<TextMergeStream<'a, Parser<'a>>>;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct SpanStyle {
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub link: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Span {
    pub text: String,
    pub style: SpanStyle,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Block {
    Paragraph(Vec<Span>),
    Code(String),
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
}

#[derive(IntoElement)]
pub struct Markdown {
    blocks: Vec<Block>,
}

impl Markdown {
    pub fn new(text: &str) -> Self {
        Self {
            blocks: parse_markdown(text),
        }
    }
}

impl RenderOnce for Markdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_blocks(self.blocks, &window.text_style(), theme::get_palette(cx))
    }
}

fn parse_markdown(text: &str) -> Vec<Block> {
    parse_blocks(&mut TextMergeStream::new(Parser::new(text)).peekable())
}

fn parse_blocks(events: &mut Events) -> Vec<Block> {
    iter::from_fn(|| parse_block(events)).flatten().collect()
}

/// Returns None when the container ends and an empty Vec for an event to skip.
fn parse_block(events: &mut Events) -> Option<Vec<Block>> {
    if events.peek().is_some_and(is_inline) {
        Some(vec![Block::Paragraph(parse_spans(
            events,
            SpanStyle::default(),
        ))])
    } else {
        match events.next()? {
            Event::Start(Tag::CodeBlock(_)) => Some(vec![Block::Code(parse_code(events))]),
            Event::Start(Tag::List(start)) => Some(vec![Block::List {
                start,
                items: parse_items(events),
            }]),
            Event::Start(_) => Some(parse_blocks(events)),
            Event::End(_) => None,
            _ => Some(Vec::new()),
        }
    }
}

fn parse_items(events: &mut Events) -> Vec<Vec<Block>> {
    iter::from_fn(|| match events.next()? {
        Event::Start(Tag::Item) => Some(parse_blocks(events)),
        _ => None,
    })
    .collect()
}

fn parse_code(events: &mut Events) -> String {
    let code: String = iter::from_fn(|| match events.next()? {
        Event::Text(text) => Some(text.into_string()),
        _ => None,
    })
    .collect();
    code.trim_end_matches('\n').to_string()
}

fn parse_spans(events: &mut Events, style: SpanStyle) -> Vec<Span> {
    iter::from_fn(|| parse_span(events, style))
        .flatten()
        .collect()
}

fn parse_span(events: &mut Events, style: SpanStyle) -> Option<Vec<Span>> {
    match events.next_if(is_inline)? {
        Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => Some(vec![Span {
            text: text.into_string(),
            style,
        }]),
        Event::Code(text) => Some(vec![Span {
            text: text.into_string(),
            style: SpanStyle {
                code: true,
                ..style
            },
        }]),
        Event::SoftBreak => Some(vec![Span {
            text: " ".to_string(),
            style,
        }]),
        Event::HardBreak => Some(vec![Span {
            text: "\n".to_string(),
            style,
        }]),
        Event::Start(Tag::Strong) => Some(parse_spans(
            events,
            SpanStyle {
                strong: true,
                ..style
            },
        )),
        Event::Start(Tag::Emphasis) => Some(parse_spans(
            events,
            SpanStyle {
                emphasis: true,
                ..style
            },
        )),
        Event::Start(Tag::Link { .. }) => Some(parse_spans(
            events,
            SpanStyle {
                link: true,
                ..style
            },
        )),
        Event::Start(_) => Some(parse_spans(events, style)),
        _ => None,
    }
}

fn is_inline(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Start(
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            )
            | Event::End(
                TagEnd::Emphasis
                    | TagEnd::Strong
                    | TagEnd::Strikethrough
                    | TagEnd::Link
                    | TagEnd::Image
            )
    )
}

fn render_blocks(blocks: Vec<Block>, base: &TextStyle, palette: &Palette) -> Div {
    div().flex().flex_col().gap_1().children(
        blocks
            .into_iter()
            .map(|block| render_block(block, base, palette)),
    )
}

fn render_block(block: Block, base: &TextStyle, palette: &Palette) -> AnyElement {
    match block {
        Block::Paragraph(spans) => render_paragraph(spans, base, palette).into_any_element(),
        Block::Code(code) => div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(palette.inset))
            .font_family(MONO_FONT)
            .child(code)
            .into_any_element(),
        Block::List { start, items } => render_list(start, items, base, palette).into_any_element(),
    }
}

fn render_paragraph(spans: Vec<Span>, base: &TextStyle, palette: &Palette) -> StyledText {
    let runs = spans
        .iter()
        .map(|span| build_run(span, base, palette))
        .collect();
    let text: String = spans.into_iter().map(|span| span.text).collect();
    StyledText::new(text).with_runs(runs)
}

fn render_list(
    start: Option<u64>,
    items: Vec<Vec<Block>>,
    base: &TextStyle,
    palette: &Palette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .children(items.into_iter().zip(0u64..).map(|(blocks, index)| {
            div()
                .flex()
                .gap_1p5()
                .child(div().flex_none().child(
                    start.map_or_else(|| "•".to_string(), |first| format!("{}.", first + index)),
                ))
                .child(render_blocks(blocks, base, palette).flex_1().min_w_0())
        }))
}

fn build_run(span: &Span, base: &TextStyle, palette: &Palette) -> TextRun {
    let font = base.font();
    let link_color: Hsla = rgb(palette.accent).into();
    TextRun {
        len: span.text.len(),
        font: Font {
            family: if span.style.code {
                MONO_FONT.into()
            } else {
                font.family.clone()
            },
            weight: if span.style.strong {
                FontWeight::BOLD
            } else {
                font.weight
            },
            style: if span.style.emphasis {
                FontStyle::Italic
            } else {
                font.style
            },
            ..font
        },
        color: if span.style.link {
            link_color
        } else {
            base.color
        },
        background_color: span
            .style
            .code
            .then(|| rgb(palette.button).into())
            .or(base.background_color),
        underline: span
            .style
            .link
            .then_some(UnderlineStyle {
                thickness: px(1.),
                color: Some(link_color),
                wavy: false,
            })
            .or(base.underline),
        strikethrough: base.strikethrough,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, style: SpanStyle) -> Span {
        Span {
            text: text.to_string(),
            style,
        }
    }

    const CODE: SpanStyle = SpanStyle {
        strong: false,
        emphasis: false,
        code: true,
        link: false,
    };

    #[test]
    fn parses_inline_code_without_backticks() {
        assert_eq!(
            parse_markdown("`call-modal.test.tsx` renders (`ui-testing.md`)"),
            vec![Block::Paragraph(vec![
                span("call-modal.test.tsx", CODE),
                span(" renders (", SpanStyle::default()),
                span("ui-testing.md", CODE),
                span(")", SpanStyle::default()),
            ])]
        );
    }

    #[test]
    fn parses_lists() {
        assert_eq!(
            parse_markdown("- one\n- **two**\n\n3. three"),
            vec![
                Block::List {
                    start: None,
                    items: vec![
                        vec![Block::Paragraph(vec![span("one", SpanStyle::default())])],
                        vec![Block::Paragraph(vec![span(
                            "two",
                            SpanStyle {
                                strong: true,
                                ..SpanStyle::default()
                            },
                        )])],
                    ],
                },
                Block::List {
                    start: Some(3),
                    items: vec![vec![Block::Paragraph(vec![span(
                        "three",
                        SpanStyle::default(),
                    )])]],
                },
            ]
        );
    }

    #[test]
    fn parses_code_block_preserving_whitespace() {
        assert_eq!(
            parse_markdown("see:\n\n```rust\nlet a  = 1;\n    b\n```"),
            vec![
                Block::Paragraph(vec![span("see:", SpanStyle::default())]),
                Block::Code("let a  = 1;\n    b".to_string()),
            ]
        );
    }
}

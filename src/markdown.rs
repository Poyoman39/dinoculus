use std::iter::{self, Peekable};
use std::ops::Range;

use gpui::{
    AnyElement, App, Div, Font, FontStyle, FontWeight, HighlightStyle, Hsla, IntoElement,
    ParentElement, RenderOnce, Styled, StyledText, TextRun, TextStyle, UnderlineStyle, Window, div,
    px, rgb, rgba,
};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd, TextMergeStream};

use crate::diff::{Side, expand_offset, expand_tabs, find_word_changes};
use crate::text_zoom::scaled_px;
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
    Suggestion(String),
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
}

struct ChangeSide {
    sign: &'static str,
    line: u32,
    word: u32,
    text: u32,
}

#[derive(IntoElement)]
pub struct Markdown {
    blocks: Vec<Block>,
    original: Option<String>,
}

impl Markdown {
    pub fn new(text: &str, original: Option<String>) -> Self {
        Self {
            blocks: parse_markdown(text),
            original,
        }
    }
}

impl RenderOnce for Markdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_blocks(
            self.blocks,
            &window.text_style(),
            theme::get_palette(cx),
            self.original.as_deref(),
        )
    }
}

fn parse_markdown(text: &str) -> Vec<Block> {
    parse_blocks(&mut TextMergeStream::new(Parser::new(text)).peekable())
}

fn parse_blocks(events: &mut Events) -> Vec<Block> {
    iter::from_fn(|| parse_block(events)).flatten().collect()
}

fn parse_block(events: &mut Events) -> Option<Vec<Block>> {
    if events.peek().is_some_and(is_inline) {
        Some(vec![Block::Paragraph(parse_spans(
            events,
            SpanStyle::default(),
        ))])
    } else {
        match events.next()? {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if &*info == "suggestion" => {
                Some(vec![Block::Suggestion(parse_code(events))])
            }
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

fn render_blocks(
    blocks: Vec<Block>,
    base: &TextStyle,
    palette: &Palette,
    original: Option<&str>,
) -> Div {
    div().flex().flex_col().gap_1().children(
        blocks
            .into_iter()
            .map(|block| render_block(block, base, palette, original)),
    )
}

fn render_block(
    block: Block,
    base: &TextStyle,
    palette: &Palette,
    original: Option<&str>,
) -> AnyElement {
    match block {
        Block::Paragraph(spans) => render_paragraph(spans, base, palette).into_any_element(),
        Block::Code(code) => div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(palette.inset))
            .font_family(MONO_FONT)
            .text_size(scaled_px(theme::CODE_SIZE))
            .child(code)
            .into_any_element(),
        Block::Suggestion(code) => render_suggestion(code, original, palette).into_any_element(),
        Block::List { start, items } => {
            render_list(start, items, base, palette, original).into_any_element()
        }
    }
}

fn render_suggestion(code: String, original: Option<&str>, palette: &Palette) -> Div {
    let added = ChangeSide {
        sign: "+",
        line: palette.added_line,
        word: palette.added_word,
        text: palette.added_text,
    };
    let removed = ChangeSide {
        sign: "−",
        line: palette.removed_line,
        word: palette.removed_word,
        text: palette.removed_text,
    };
    div()
        .flex()
        .flex_col()
        .px_1()
        .pb_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.inset))
        .child(
            div()
                .px_1()
                .py_0p5()
                .text_size(scaled_px(11.))
                .text_color(rgb(palette.text_muted))
                .child("Suggested change"),
        )
        .children(original.map(|original| {
            render_change(
                original,
                &find_word_changes(original, &code, Side::Left),
                &removed,
            )
        }))
        .child(render_change(
            &code,
            &original.map_or_else(Vec::new, |original| {
                find_word_changes(original, &code, Side::Right)
            }),
            &added,
        ))
}

fn render_change(text: &str, changes: &[Range<usize>], side: &ChangeSide) -> Div {
    div()
        .flex()
        .flex_col()
        .font_family(MONO_FONT)
        .text_size(scaled_px(theme::CODE_SIZE))
        .children(
            text.split_terminator('\n')
                .scan(0, |start, line| {
                    let range = *start..*start + line.len();
                    *start = range.end + 1;
                    Some((line, range))
                })
                .map(|(line, range)| {
                    div()
                        .flex()
                        .rounded_sm()
                        .bg(rgba(side.line))
                        .child(
                            div()
                                .flex_none()
                                .w(scaled_px(16.))
                                .text_center()
                                .text_color(rgb(side.text))
                                .child(side.sign),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pr_2()
                                .child(StyledText::new(expand_tabs(line)).with_highlights(
                                    clip_changes(changes, range, line, side.word),
                                )),
                        )
                }),
        )
}

fn clip_changes(
    changes: &[Range<usize>],
    line: Range<usize>,
    text: &str,
    color: u32,
) -> Vec<(Range<usize>, HighlightStyle)> {
    changes
        .iter()
        .map(|change| change.start.max(line.start)..change.end.min(line.end))
        .filter(|change| change.start < change.end)
        .map(|change| {
            (
                expand_offset(text, change.start - line.start)
                    ..expand_offset(text, change.end - line.start),
                HighlightStyle {
                    background_color: Some(rgba(color).into()),
                    ..HighlightStyle::default()
                },
            )
        })
        .collect()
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
    original: Option<&str>,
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
                .child(
                    render_blocks(blocks, base, palette, original)
                        .flex_1()
                        .min_w_0(),
                )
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

    #[test]
    fn parses_suggestion_block_apart_from_code() {
        assert_eq!(
            parse_markdown("```suggestion\n    let b = 2;\n```\n\n```suggestions\nx\n```"),
            vec![
                Block::Suggestion("    let b = 2;".to_string()),
                Block::Code("x".to_string()),
            ]
        );
    }
}

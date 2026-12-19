use std::iter::{self, Peekable};
use std::ops::Range;

use cpui::Ui;
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd, TextMergeStream};

use crate::diff::expand_offset;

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

pub fn show_markdown(ui: &mut Ui<'_>, text: &str, original: Option<&str>) {
    let blocks = parse_markdown(text);
    ui.text(format_args!(
        "{} blocks{}",
        blocks.len(),
        original.map_or("", |_| " ±")
    ));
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

fn clip_changes(changes: &[Range<usize>], line: Range<usize>, text: &str) -> Vec<Range<usize>> {
    changes
        .iter()
        .map(|change| change.start.max(line.start)..change.end.min(line.end))
        .filter(|change| change.start < change.end)
        .map(|change| {
            expand_offset(text, change.start - line.start)
                ..expand_offset(text, change.end - line.start)
        })
        .collect()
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

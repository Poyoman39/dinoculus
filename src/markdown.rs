use std::iter::{self, Peekable};
use std::ops::Range;

use cpui::{Align, RichTextUi, Ui};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd, TextMergeStream};

use crate::diff::{Side, expand_offset, expand_tabs, find_word_changes};
use crate::theme::{self, Palette};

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
    let palette = theme::get_palette(ui);
    show_blocks(ui, &parse_markdown(text), palette, original);
}

fn show_blocks(ui: &mut Ui<'_>, blocks: &[Block], palette: &Palette, original: Option<&str>) {
    ui.column().w_fill().gap(4).children(|ui| {
        for block in blocks {
            show_block(ui, block, palette, original);
        }
    });
}

fn show_block(ui: &mut Ui<'_>, block: &Block, palette: &Palette, original: Option<&str>) {
    match block {
        Block::Paragraph(spans) => show_paragraph(ui, spans, palette),
        Block::Code(code) => ui
            .column()
            .w_fill()
            .px(8)
            .py(4)
            .rounded(6)
            .bg(theme::rgb(palette.inset))
            .mono()
            .text_size(theme::CODE_SIZE)
            .children(|ui| {
                ui.text(code);
            }),
        Block::Suggestion(code) => show_suggestion(ui, code, original, palette),
        Block::List { start, items } => show_list(ui, *start, items, palette, original),
    }
}

fn show_paragraph(ui: &mut Ui<'_>, spans: &[Span], palette: &Palette) {
    ui.rich_text::<()>(|runs| {
        for span in spans {
            add_run(runs, span, palette);
        }
    })
    .w_fill();
}

fn add_run(runs: &mut RichTextUi<'_, '_, ()>, span: &Span, palette: &Palette) {
    let run = if span.style.code {
        runs.code(&span.text)
    } else {
        runs.text(&span.text)
    };
    let run = if span.style.strong {
        run.font_bold()
    } else {
        run
    };
    let run = if span.style.emphasis {
        run.italic()
    } else {
        run
    };
    if span.style.link {
        run.text_color(theme::rgb(palette.accent)).underline();
    }
}

fn show_list(
    ui: &mut Ui<'_>,
    start: Option<u64>,
    items: &[Vec<Block>],
    palette: &Palette,
    original: Option<&str>,
) {
    ui.column().w_fill().gap(2).children(|ui| {
        for (blocks, index) in items.iter().zip(0u64..) {
            ui.row().w_fill().items_start().gap(6).children(|ui| {
                match start {
                    Some(first) => ui.text(format_args!("{}.", first + index)),
                    None => ui.text("•"),
                };
                show_blocks(ui, blocks, palette, original);
            });
        }
    });
}

fn show_suggestion(ui: &mut Ui<'_>, code: &str, original: Option<&str>, palette: &Palette) {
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
    ui.column()
        .w_fill()
        .px(4)
        .pb(4)
        .rounded(6)
        .border(1, theme::rgb(palette.border))
        .bg(theme::rgb(palette.inset))
        .children(|ui| {
            ui.row().px(4).py(2).children(|ui| {
                ui.text("Suggested change")
                    .text_size(11)
                    .text_color(theme::rgb(palette.text_muted));
            });
            if let Some(original) = original {
                show_change(
                    ui,
                    original,
                    &find_word_changes(original, code, Side::Left),
                    &removed,
                );
            }
            let changes = original.map_or_else(Vec::new, |original| {
                find_word_changes(original, code, Side::Right)
            });
            show_change(ui, code, &changes, &added);
        });
}

fn show_change(ui: &mut Ui<'_>, text: &str, changes: &[Range<usize>], side: &ChangeSide) {
    let lines = text.split_terminator('\n').scan(0, |start, line| {
        let range = *start..*start + line.len();
        *start = range.end + 1;
        Some((line, range))
    });
    ui.column()
        .w_fill()
        .mono()
        .text_size(theme::CODE_SIZE)
        .children(|ui| {
            for (line, range) in lines {
                let expanded = expand_tabs(line);
                let highlights = clip_changes(changes, range, line);
                ui.row()
                    .w_fill()
                    .items_start()
                    .pr(8)
                    .rounded(2)
                    .bg(theme::rgba(side.line))
                    .children(|ui| {
                        ui.text(side.sign)
                            .w(16)
                            .text_align(Align::Center)
                            .text_color(theme::rgb(side.text));
                        ui.rich_text::<()>(|runs| {
                            for (segment, changed) in split_highlights(&expanded, &highlights) {
                                let run = runs.text(segment);
                                if changed {
                                    run.bg(theme::rgba(side.word));
                                }
                            }
                        })
                        .w_fill();
                    });
            }
        });
}

fn split_highlights<'t>(text: &'t str, highlights: &[Range<usize>]) -> Vec<(&'t str, bool)> {
    let edges: Vec<usize> = iter::once(0)
        .chain(highlights.iter().flat_map(|range| [range.start, range.end]))
        .chain(iter::once(text.len()))
        .collect();
    edges
        .windows(2)
        .zip([false, true].into_iter().cycle())
        .filter(|(edge, _)| edge[0] < edge[1])
        .map(|(edge, changed)| (&text[edge[0]..edge[1]], changed))
        .collect()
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

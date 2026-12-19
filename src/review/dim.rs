use cpui::Ui;

use crate::review::{ReviewView, Row};

#[derive(Clone, Copy, PartialEq)]
enum DimMode {
    Off,
    CommentedFiles,
    AllFiles,
}

const DIM_MODES: [(DimMode, &str, f32); 3] = [
    (DimMode::Off, "Off", 2.),
    (DimMode::CommentedFiles, "Commented files only", 10.),
    (DimMode::AllFiles, "All files", 18.),
];

const KNOB_COLOR: u32 = 0xffffff;

const DIM_OPACITY: f32 = 0.2;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Dimming {
    mode: DimMode,
    hovered_row: Option<usize>,
}

impl Default for Dimming {
    fn default() -> Self {
        Dimming {
            mode: DimMode::CommentedFiles,
            hovered_row: None,
        }
    }
}

impl ReviewView {
    pub(super) fn cycle_dim(&mut self) {
        self.dimming = Dimming {
            mode: DIM_MODES[(self.dimming.mode as usize + 1) % DIM_MODES.len()].0,
            ..self.dimming
        };
    }

    pub(super) fn is_row_dimmed(&self, kind: Option<Row>) -> bool {
        let is_code = matches!(
            kind,
            Some(Row::Hunk(..) | Row::Line(_) | Row::Expanded(..) | Row::Tail(_))
        );
        is_code
            && get_row_file(kind).is_some_and(|file| match self.dimming.mode {
                DimMode::Off => false,
                DimMode::AllFiles => true,
                DimMode::CommentedFiles => self.has_comments(file),
            })
            && (self.is_comment_hovered() || self.comment_focused)
    }

    pub(super) fn set_hovered_row(&mut self, row: usize, hovered: bool) {
        self.dimming = Dimming {
            hovered_row: match (hovered, self.dimming.hovered_row) {
                (true, _) => Some(row),
                (false, Some(current)) if current == row => None,
                (false, current) => current,
            },
            ..self.dimming
        };
    }

    fn is_comment_hovered(&self) -> bool {
        matches!(
            self.dimming
                .hovered_row
                .and_then(|row| self.rows.get(row).copied()),
            Some(Row::Thread(_) | Row::ResolvedThread(_) | Row::Comment(_) | Row::Editor)
        )
    }

    fn has_comments(&self, file: usize) -> bool {
        self.comments.keys().any(|anchor| anchor.file == file)
            || self.threads.iter().any(|placed| {
                !placed.thread.resolved && placed.anchor.is_some_and(|anchor| anchor.file == file)
            })
    }
}

pub(super) fn show_dim_switch(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let (_, name, _) = DIM_MODES[view.dimming.mode as usize];
    ui.text(format_args!("Dim code: {name}"));
}

fn get_row_file(row: Option<Row>) -> Option<usize> {
    match row? {
        Row::File(file)
        | Row::Preview(file)
        | Row::Hunk(file, _)
        | Row::Expanded(file, ..)
        | Row::Tail(file) => Some(file),
        Row::Line(anchor) => Some(anchor.file),
        Row::UnplacedThreads(file) => Some(file),
        Row::Thread(_) | Row::ResolvedThread(_) | Row::Comment(_) | Row::Editor | Row::Step(_) => {
            None
        }
    }
}

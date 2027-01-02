use egui_pop_editors::buffer::Buffer;
use egui_pop_editors::highlight::{Highlighter, Kind, Run, Runs};
use geomera::{SourceEntityKind, SourceHighlight};
use smallvec::SmallVec;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const GENERATION_LINES: usize = 256;
const GENERATION_TEXT_BYTES: usize = 64 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024;
const ROW_SLOTS: usize = 128;

const X_AXIS_KIND: Kind = Kind::Tag;
const Y_AXIS_KIND: Kind = Kind::Macro;

#[derive(Default)]
struct Generation {
    lines: HashMap<Arc<str>, Runs>,
    text_bytes: usize,
}

type CachedLine = (Arc<str>, Runs);
type EntityNames = HashMap<Arc<str>, SourceEntityKind>;

struct LineCache {
    recent: Generation,
    previous: Generation,
    rows: Box<[Option<CachedLine>]>,
}

impl Default for LineCache {
    fn default() -> Self {
        Self {
            recent: Generation::default(),
            previous: Generation::default(),
            rows: vec![None; ROW_SLOTS].into_boxed_slice(),
        }
    }
}

impl LineCache {
    fn invalidate(&mut self, changed: &HashSet<&str>) {
        let affected = |line: &str| {
            line.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .any(|word| changed.contains(word))
        };
        for generation in [&mut self.recent, &mut self.previous] {
            generation.lines.retain(|line, _| {
                let remove = affected(line);
                if remove {
                    generation.text_bytes -= line.len();
                }
                !remove
            });
        }
        for row in &mut self.rows {
            if row.as_ref().is_some_and(|(line, _)| affected(line)) {
                *row = None;
            }
        }
    }

    fn runs(&mut self, index: usize, line: &str, highlight: impl FnOnce() -> Runs) -> Runs {
        let slot = index % ROW_SLOTS;
        if let Some((text, runs)) = &self.rows[slot]
            && text.as_ref() == line
        {
            return Arc::clone(runs);
        }
        if let Some((text, runs)) = self
            .recent
            .lines
            .get_key_value(line)
            .or_else(|| self.previous.lines.get_key_value(line))
        {
            self.rows[slot] = Some((Arc::clone(text), Arc::clone(runs)));
            return Arc::clone(runs);
        }
        let runs = highlight();
        if line.len() <= MAX_LINE_BYTES {
            if self.recent.lines.len() == GENERATION_LINES
                || self.recent.text_bytes + line.len() > GENERATION_TEXT_BYTES
            {
                // Retain one generation after rollover so scrolling back does not
                // retokenize both sides of a cache boundary.
                std::mem::swap(&mut self.recent, &mut self.previous);
                self.recent.lines.clear();
                self.recent.text_bytes = 0;
                self.rows.fill(None);
            }
            let text: Arc<str> = Arc::from(line);
            self.recent.text_bytes += line.len();
            self.recent
                .lines
                .insert(Arc::clone(&text), Arc::clone(&runs));
            self.rows[slot] = Some((text, Arc::clone(&runs)));
        }
        runs
    }
}

struct EntityDeclaration {
    row: usize,
    name: Arc<str>,
    kind: SourceEntityKind,
}

pub(super) struct SketchHighlighter {
    cache: LineCache,
    declarations: Vec<EntityDeclaration>,
    entity_names: EntityNames,
    first_edited: Option<usize>,
    edit_boundary: Option<Arc<AtomicUsize>>,
}

impl Default for SketchHighlighter {
    fn default() -> Self {
        Self {
            cache: LineCache::default(),
            declarations: Vec::new(),
            entity_names: EntityNames::new(),
            first_edited: Some(0),
            edit_boundary: None,
        }
    }
}

impl SketchHighlighter {
    pub(super) fn observe_edits(mut self, earliest: Arc<AtomicUsize>) -> Self {
        self.edit_boundary = Some(earliest);
        self
    }

    fn update_entity_names(&mut self, buffer: &Buffer) {
        let Some(first) = self.first_edited.take() else {
            return;
        };
        let old_len = self.declarations.len();
        let retained = self.declarations.partition_point(|entry| entry.row < first);
        self.declarations.truncate(retained);
        for (row, line) in buffer.lines().iter().enumerate().skip(first) {
            for (name, kind) in geomera::source_entity_names(line) {
                let name = self
                    .entity_names
                    .get_key_value(name)
                    .map_or_else(|| Arc::from(name), |(name, _)| Arc::clone(name));
                self.declarations
                    .push(EntityDeclaration { row, name, kind });
            }
        }
        if retained == old_len && retained == self.declarations.len() {
            return;
        }
        let mut names =
            EntityNames::with_capacity(self.entity_names.len().min(self.declarations.len()));
        for EntityDeclaration { name, kind, .. } in &self.declarations {
            // During edits a name may temporarily refer to both kinds of entity.
            let entry = names.entry(Arc::clone(name)).or_insert(*kind);
            if *kind == SourceEntityKind::Point {
                *entry = *kind;
            }
        }
        if names == self.entity_names {
            return;
        }
        let changed = names
            .keys()
            .chain(self.entity_names.keys())
            .filter(|name| names.get(*name) != self.entity_names.get(*name))
            .map(AsRef::as_ref)
            .collect();
        self.cache.invalidate(&changed);
        self.entity_names = names;
    }
}

impl Highlighter for SketchHighlighter {
    fn name(&self) -> String {
        "Geomera".into()
    }

    fn edited(&mut self, first: usize) {
        if let Some(earliest) = &self.edit_boundary {
            earliest.fetch_min(first, Ordering::Relaxed);
        }
        self.first_edited = Some(
            self.first_edited
                .map_or(first, |earlier| earlier.min(first)),
        );
    }

    fn highlight(&mut self, buffer: &Buffer, lines: Range<usize>, _: usize) -> Vec<Option<Runs>> {
        self.update_entity_names(buffer);
        lines
            .map(|index| {
                let line = buffer.line(index);
                Some(
                    self.cache
                        .runs(index, line, || highlight_line(line, &self.entity_names)),
                )
            })
            .collect()
    }
}

fn highlight_line(line: &str, entities: &EntityNames) -> Runs {
    let runs: SmallVec<[Run; 16]> = source_runs(line, |name| entities.get(name).copied()).collect();
    Arc::from(runs.as_slice())
}

pub(super) fn source_runs<'a>(
    line: &'a str,
    entity: impl Fn(&str) -> Option<SourceEntityKind> + 'a,
) -> impl Iterator<Item = Run> {
    geomera::source_highlights_with_entity_kinds(line, entity).map(|span| {
        let (bytes, kind) = match span {
            SourceHighlight::Keyword(bytes) | SourceHighlight::DeclarationKeyword(bytes, _) => {
                (bytes, Kind::Keyword)
            }
            SourceHighlight::XAxis(bytes) | SourceHighlight::XCoordinate(bytes) => {
                (bytes, X_AXIS_KIND)
            }
            SourceHighlight::YAxis(bytes) | SourceHighlight::YCoordinate(bytes) => {
                (bytes, Y_AXIS_KIND)
            }
            SourceHighlight::Comment(bytes) => (bytes, Kind::Comment),
            SourceHighlight::Declaration(bytes)
            | SourceHighlight::PathDeclaration(bytes)
            | SourceHighlight::Path(bytes) => (bytes, Kind::Type),
            SourceHighlight::Point(bytes)
            | SourceHighlight::PointDeclaration(bytes)
            | SourceHighlight::Origin(bytes) => (bytes, Kind::Constant),
            SourceHighlight::Number(bytes) => (bytes, Kind::Number),
            SourceHighlight::Center(bytes) | SourceHighlight::Property(bytes, _) => {
                (bytes, Kind::Function)
            }
            SourceHighlight::Operator(bytes) => (bytes, Kind::Operator),
        };
        Run { bytes, kind }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, Context};
    use egui_pop_core::theme;
    use egui_pop_editors::buffer::{Change, Pos};
    use egui_pop_editors::tokens::EditorTokens;
    use std::sync::Arc;

    #[test]
    fn axes_and_coordinate_properties_use_the_preview_label_colours() {
        let points = EntityNames::from([(Arc::from("P"), SourceEntityKind::Point)]);
        let highlighted = |line: &str| {
            highlight_line(line, &points)
                .iter()
                .filter(|run| matches!(run.kind, Kind::Tag | Kind::Macro | Kind::Constant))
                .map(|run| (line[run.bytes.clone()].to_owned(), run.kind))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            highlighted("point joint = intersection(X, Y) # X Y"),
            [
                ("joint".into(), Kind::Constant),
                ("X".into(), Kind::Tag),
                ("Y".into(), Kind::Macro),
            ]
        );
        assert_eq!(
            highlighted("P.x = 5"),
            [("P".into(), Kind::Constant), ("x".into(), Kind::Tag)]
        );
        assert_eq!(
            highlighted("P.y = 8"),
            [("P".into(), Kind::Constant), ("y".into(), Kind::Macro)]
        );

        let ctx = Context::default();
        theme::install(&ctx, &crate::editor_theme());
        let colors = EditorTokens::of(&ctx);
        let tokens = theme::Tokens::of(&ctx);
        assert_eq!(colors.kind(Kind::Tag), tokens.status.danger);
        assert_eq!(colors.kind(Kind::Macro), tokens.status.success);
    }

    #[test]
    fn point_declarations_and_references_use_one_dark_yellow() {
        let mut highlighter = SketchHighlighter::default();
        let buffer = Buffer::from_text(
            "sketch example\n    line Edge = A -- Cut\n    point A, B\n    construction point Cut = intersection(Edge, Guide.support)\n    constrain\n        Cut.x = 5 # Cut\n        A = origin",
        );
        let runs = highlighter.highlight(&buffer, 0..buffer.line_count(), 500);
        let points = |index: usize| {
            runs[index]
                .as_ref()
                .unwrap()
                .iter()
                .filter(|run| run.kind == Kind::Constant)
                .map(|run| &buffer.line(index)[run.bytes.clone()])
                .collect::<Vec<_>>()
        };
        assert_eq!(points(1), ["A", "Cut"]);
        assert_eq!(points(2), ["A", "B"]);
        assert_eq!(points(3), ["Cut"]);
        assert_eq!(points(5), ["Cut"]);
        assert_eq!(points(6), ["A", "origin"]);

        let ctx = Context::default();
        theme::install(&ctx, &crate::editor_theme());
        let colors = EditorTokens::of(&ctx);
        assert_eq!(
            colors.kind(Kind::Constant),
            Color32::from_rgb(0xe5, 0xc0, 0x7b)
        );
        assert_eq!(
            colors.kind(Kind::Keyword),
            Color32::from_rgb(0x61, 0xaf, 0xef)
        );
        assert_eq!(colors.kind(Kind::Type), Color32::from_rgb(0xc9, 0xa0, 0xdc));
        assert_eq!(
            colors.kind(Kind::Number),
            Color32::from_rgb(0x73, 0xc7, 0xb8)
        );
    }

    #[test]
    fn path_references_match_declarations_and_recolour_after_edits() {
        let mut highlighter = SketchHighlighter::default();
        let mut buffer = Buffer::from_text(
            "    line AB = A -- B\n    constrain\n        H.center = A\n        AB.length = 80\n    circle G, H",
        );
        let before = highlighter.highlight(&buffer, 0..5, 500);
        let tokens = |row: &Option<Runs>, line: &str, kind| {
            row.as_ref()
                .unwrap()
                .iter()
                .filter(|run| run.kind == kind)
                .map(|run| line[run.bytes.clone()].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(tokens(&before[0], buffer.line(0), Kind::Type), ["AB"]);
        assert_eq!(tokens(&before[2], buffer.line(2), Kind::Type), ["H"]);
        assert_eq!(
            tokens(&before[2], buffer.line(2), Kind::Function),
            ["center"]
        );
        assert_eq!(tokens(&before[3], buffer.line(3), Kind::Type), ["AB"]);
        assert_eq!(tokens(&before[4], buffer.line(4), Kind::Type), ["G", "H"]);

        buffer.apply(&Change::new(Pos::new(4, 14), Pos::new(4, 15), "I"));
        highlighter.edited(4);
        let after = highlighter.highlight(&buffer, 0..5, 500);
        assert!(tokens(&after[2], buffer.line(2), Kind::Type).is_empty());
        assert!(Arc::ptr_eq(
            before[3].as_ref().unwrap(),
            after[3].as_ref().unwrap()
        ));
    }

    #[test]
    fn editing_a_point_declaration_recolors_earlier_references() {
        let mut highlighter = SketchHighlighter::default();
        let mut buffer =
            Buffer::from_text("sketch example\n    line Edge = A -- B\n    point A, B");
        let before = highlighter.highlight(&buffer, 0..3, 500);
        buffer.apply(&Change::new(Pos::new(2, 10), Pos::new(2, 11), "C"));
        highlighter.edited(2);
        let after = highlighter.highlight(&buffer, 0..3, 500);
        let count = |runs: &Option<Runs>| {
            runs.as_ref()
                .unwrap()
                .iter()
                .filter(|run| run.kind == Kind::Constant)
                .count()
        };
        assert_eq!(count(&before[1]), 2);
        assert_eq!(count(&after[1]), 1);
        assert!(Arc::ptr_eq(
            before[0].as_ref().unwrap(),
            after[0].as_ref().unwrap()
        ));
    }

    #[test]
    fn changing_an_entity_kind_recolors_its_cached_references() {
        let mut highlighter = SketchHighlighter::default();
        let mut buffer = Buffer::from_text("sketch sample\n    on P Guide\n    point Guide");
        let before = highlighter.highlight(&buffer, 0..3, 500);
        buffer.apply(&Change::new(Pos::new(2, 4), Pos::new(2, 9), "circle"));
        highlighter.edited(2);
        let after = highlighter.highlight(&buffer, 0..3, 500);
        assert_eq!(
            before[1].as_ref().unwrap().last().unwrap().kind,
            Kind::Constant
        );
        assert_eq!(after[1].as_ref().unwrap().last().unwrap().kind, Kind::Type);
        assert!(Arc::ptr_eq(
            before[0].as_ref().unwrap(),
            after[0].as_ref().unwrap()
        ));
    }

    #[test]
    fn changing_and_shifting_rows_reuses_runs_for_identical_text() {
        let mut highlighter = SketchHighlighter::default();
        let mut buffer = Buffer::from_text("sketch example\n    point A\n    point B");
        let original = highlighter.highlight(&buffer, 0..3, 500);
        buffer.apply(&Change::new(
            Pos::new(1, 0),
            Pos::new(2, 0),
            "# inserted\n    point C\n",
        ));
        highlighter.edited(1);
        let current = highlighter.highlight(&buffer, 0..4, 500);
        let runs = |row: &Option<Runs>| row.clone().unwrap();
        assert!(Arc::ptr_eq(&runs(&original[0]), &runs(&current[0])));
        assert!(Arc::ptr_eq(&runs(&original[2]), &runs(&current[3])));
        assert!(!Arc::ptr_eq(&runs(&original[1]), &runs(&current[2])));
    }

    #[test]
    fn cache_rollover_retains_recently_visible_lines() {
        let mut highlighter = SketchHighlighter::default();
        let source = (0..GENERATION_LINES + 1)
            .map(|index| format!("    point P{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let buffer = Buffer::from_text(&source);
        let original = highlighter.highlight(&buffer, 0..GENERATION_LINES, 500);
        highlighter.highlight(&buffer, GENERATION_LINES..GENERATION_LINES + 1, 500);
        let returned = highlighter.highlight(&buffer, 0..1, 500);
        assert!(Arc::ptr_eq(
            original[0].as_ref().unwrap(),
            returned[0].as_ref().unwrap()
        ));
    }
}

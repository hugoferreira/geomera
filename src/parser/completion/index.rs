use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(super) type EntityNames = HashMap<Arc<str>, DeclarationKind>;

/// Reusable declarations and indentation context for completion in an unfinished sketch.
///
/// Build it from source once, then update the suffix beginning at the earliest
/// changed line. This analysis reads source only and does not solve geometry.
#[derive(Default)]
pub struct CompletionIndex {
    lines: Vec<IndexedLine>,
    entities: EntityNames,
    parameters: BTreeSet<Arc<str>>,
    references: BTreeMap<Arc<str>, bool>,
    grid: bool,
}

pub(super) struct Declarations<'a> {
    pub(super) entities: &'a EntityNames,
    pub(super) parameters: &'a BTreeSet<Arc<str>>,
    pub(super) references: &'a BTreeMap<Arc<str>, bool>,
    pub(super) grid: bool,
    pub(super) scope: Scope,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Header,
    Invalid,
    Sketch {
        body_indent: Option<usize>,
        constraints: Option<ConstraintBlock>,
        render: Option<RenderBlock>,
    },
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct RenderBlock {
    indent: Option<usize>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct ConstraintBlock {
    indent: Option<usize>,
    rigid: bool,
    member_indent: Option<usize>,
}

struct IndexedLine {
    text: Box<str>,
    outgoing: State,
    symbols: Symbols,
}

#[derive(Default, PartialEq, Eq)]
enum Symbols {
    #[default]
    None,
    Grid,
    Parameter(Arc<str>),
    Reference(Arc<str>, ReferenceSelector),
    Entities(DeclarationKind, Vec<Arc<str>>),
}

#[derive(PartialEq, Eq)]
enum ReferenceSelector {
    Call(K),
    Property(Arc<str>, Property),
}

impl CompletionIndex {
    pub fn from_source(source: &str) -> Self {
        let mut index = Self::default();
        index.replace_suffix(0, source.lines());
        index
    }

    /// Replace the lines from `first` through the end of the sketch.
    /// Line strings should omit their terminators.
    pub fn replace_suffix<'a>(&mut self, first: usize, lines: impl IntoIterator<Item = &'a str>) {
        assert!(
            first <= self.lines.len(),
            "completion update starts past the indexed lines"
        );
        let mut incoming = self.incoming(first);
        let mut previous_incoming = incoming;
        let mut changed_symbols = false;
        let mut end = first;
        for text in lines {
            let current = self.lines.get_mut(end);
            if let Some(current) = current.as_deref() {
                let same_incoming = previous_incoming == incoming;
                // Preserve the previous revision's state before replacing this row.
                previous_incoming = current.outgoing;
                if same_incoming && current.text.as_ref() == text {
                    incoming = current.outgoing;
                    end += 1;
                    continue;
                }
            }
            let (outgoing, scope) = incoming.read(text, false);
            let symbols = if scope == Some(Scope::Sketch) {
                symbols(text)
            } else {
                Symbols::None
            };
            let next = IndexedLine {
                text: text.into(),
                outgoing,
                symbols,
            };
            if let Some(current) = current {
                changed_symbols |= current.symbols != next.symbols;
                *current = next;
            } else {
                changed_symbols |= next.symbols != Symbols::None;
                self.lines.push(next);
            }
            end += 1;
            incoming = outgoing;
        }
        changed_symbols |= self.lines[end..]
            .iter()
            .any(|line| line.symbols != Symbols::None);
        self.lines.truncate(end);
        if changed_symbols {
            self.rebuild_symbols();
        }
    }

    fn incoming(&self, row: usize) -> State {
        row.checked_sub(1)
            .and_then(|previous| self.lines.get(previous))
            .map_or(State::Header, |line| line.outgoing)
    }

    pub(super) fn declarations(&self, row: usize, line: &str) -> Option<Declarations<'_>> {
        Some(Declarations {
            entities: &self.entities,
            parameters: &self.parameters,
            references: &self.references,
            grid: self.grid,
            scope: self.incoming(row).read(line, true).1?,
        })
    }

    fn rebuild_symbols(&mut self) {
        self.entities.clear();
        self.parameters.clear();
        self.references.clear();
        self.grid = false;
        for line in &self.lines {
            match &line.symbols {
                Symbols::None => {}
                Symbols::Grid => self.grid = true,
                Symbols::Parameter(name) => {
                    self.parameters.insert(name.clone());
                }
                Symbols::Reference(..) => {}
                Symbols::Entities(kind, names) => {
                    for name in names {
                        self.entities.entry(Arc::clone(name)).or_insert(*kind);
                    }
                }
            }
        }
        for line in &self.lines {
            if let Symbols::Reference(name, selector) = &line.symbols {
                let placement = match selector {
                    ReferenceSelector::Call(operation) => *operation != K::Angle,
                    ReferenceSelector::Property(receiver, property)
                        if self
                            .entities
                            .get(receiver)
                            .is_some_and(|entity| entity.has_graphical_measurement(*property)) =>
                    {
                        property.allows_dimension_placement()
                    }
                    ReferenceSelector::Property(..) => continue,
                };
                self.references.insert(Arc::clone(name), placement);
            }
        }
    }
}

impl State {
    fn read(self, line: &str, include_empty: bool) -> (Self, Option<Scope>) {
        let code = line.split('#').next().unwrap_or_default();
        let content = code.trim_start_matches(' ');
        let indent = code.len() - content.len();
        let content = content.trim_end();
        if content.is_empty() && !include_empty {
            return (self, None);
        }
        let Self::Sketch {
            body_indent,
            constraints,
            render,
        } = self
        else {
            let next = if self == Self::Header
                && indent == 0
                && matches!(syntax::tokens(content).next(), Some((Word(K::Sketch), _)))
            {
                Self::Sketch {
                    body_indent: None,
                    constraints: None,
                    render: None,
                }
            } else {
                Self::Invalid
            };
            return (next, None);
        };
        let body_indent = body_indent.unwrap_or(indent);
        let (constraints, render, scope) = match indent.cmp(&body_indent) {
            std::cmp::Ordering::Less => (None, None, None),
            std::cmp::Ordering::Equal => (
                (content == K::Constrain.spelling()).then(ConstraintBlock::default),
                (content == K::Render.spelling()).then(RenderBlock::default),
                Some(Scope::Sketch),
            ),
            std::cmp::Ordering::Greater if let Some(mut block) = render => {
                let scope =
                    (indent == *block.indent.get_or_insert(indent)).then_some(Scope::Render);
                (None, Some(block), scope)
            }
            std::cmp::Ordering::Greater => {
                let Some(mut block) = constraints else {
                    return (self, None);
                };
                let base = *block.indent.get_or_insert(indent);
                let scope = if indent == base {
                    // Only rigid headers can open a nested block.
                    block.rigid = content.split_ascii_whitespace().last()
                        == Some(K::Rigid.spelling())
                        && matches!(
                            constraint_body(&statement_tokens(content)),
                            [Word(K::Rigid)]
                        );
                    block.member_indent = None;
                    Some(Scope::Constraint)
                } else if indent > base
                    && block.rigid
                    && indent == *block.member_indent.get_or_insert(indent)
                {
                    Some(Scope::Rigid)
                } else {
                    None
                };
                (Some(block), None, scope)
            }
        };
        (
            Self::Sketch {
                body_indent: Some(body_indent),
                constraints,
                render,
            },
            scope,
        )
    }
}

fn symbols(line: &str) -> Symbols {
    let mut tokens =
        syntax::tokens(line.split('#').next().unwrap_or_default()).map(|(token, _)| token);
    let head = match tokens.next() {
        Some(Word(K::Construction)) => tokens.next(),
        head => head,
    };
    let Some(Word(declaration)) = head else {
        return Symbols::None;
    };
    match declaration {
        K::Grid => Symbols::Grid,
        K::Param => tokens
            .next()
            .map(Token::text)
            .filter(|name| identifier(name))
            .map_or(Symbols::None, |name| Symbols::Parameter(name.into())),
        K::Reference => {
            let Some(name) = tokens
                .next()
                .map(Token::text)
                .filter(|name| identifier(name))
            else {
                return Symbols::None;
            };
            match tokens.nth(1) {
                Some(Word(
                    operation @ (K::Distance | K::Offset | K::Projection | K::Angle | K::Diameter),
                )) if tokens.next() == Some(Punct(S::Open)) => {
                    Symbols::Reference(name.into(), ReferenceSelector::Call(operation))
                }
                Some(token) => {
                    Property::split(token.text()).map_or(Symbols::None, |(receiver, property)| {
                        Symbols::Reference(
                            name.into(),
                            ReferenceSelector::Property(receiver.into(), property),
                        )
                    })
                }
                None => Symbols::None,
            }
        }
        _ if SourceDeclarationKind::declared_by(declaration).is_some() => {
            let first = tokens.nth(2);
            let second = tokens.next();
            let kind = DeclarationKind {
                declaration,
                ellipse_trim: declaration == K::Ellipse && second == Some(Word(K::From)),
                trim_guide: matches!(
                    (declaration, first, second),
                    (K::Line | K::Arc, _, _)
                        | (K::Ellipse, Some(_), Some(Word(K::Axes)))
                        | (K::Spline, Some(Word(K::Controls)), _)
                ),
            };
            let names = source_entity_names(line)
                .filter(|(name, _)| identifier(name))
                .map(|(name, _)| name.into())
                .collect();
            Symbols::Entities(kind, names)
        }
        _ => Symbols::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(index: &CompletionIndex, source: &str, row: usize) -> Option<Vec<String>> {
        let line = source.lines().nth(row).unwrap();
        let result = CompletionQuery::at(line, line.len())?.complete(index, row)?;
        let labels = match result {
            SourceCompletion::Declaration(result) => {
                result.items.into_iter().map(|item| item.0).collect()
            }
            SourceCompletion::Point(result) => {
                result.items.into_iter().map(|item| item.0).collect()
            }
            SourceCompletion::Constraint(result) => {
                result.items.into_iter().map(|item| item.0).collect()
            }
        };
        Some(labels)
    }

    #[test]
    fn edited_suffix_matches_a_fresh_index_across_scopes_and_declarations() {
        let initial = "sketch demo\n    point A, B, O\n    arc Cap = A -- B around O\n    constrain\n        rigid\n            A.\n        O = midpoint(A, ";
        let mut index = CompletionIndex::from_source(initial);
        for (first, source) in [
            (
                6,
                "sketch demo\n    point A, B, O\n    arc Cap = A -- B around O\n    constrain\n        rigid\n            A.\n        O = midpoint(A, B",
            ),
            (
                1,
                "sketch demo\n    point A, C, O\n    arc Cap = A -- B around O\n    constrain\n        rigid\n            A.\n        O = midpoint(A, ",
            ),
            (
                3,
                "sketch demo\n    point A, C, O\n    arc Cap = A -- B around O\n    constrain\n        horizontal AB\n        O = midpoint(A, ",
            ),
            (
                3,
                "sketch demo\n    point A, C, O\n    arc Cap = A -- B around O\n    render\n        horizontal AB\n        O = midpoint(A, ",
            ),
            (0, "sketch demo\n    line Edge = A -- \n    point A, C"),
        ] {
            index.replace_suffix(first, source.lines().skip(first));
            let fresh = CompletionIndex::from_source(source);
            for row in 0..source.lines().count() {
                assert_eq!(
                    names(&index, source, row),
                    names(&fresh, source, row),
                    "{source} at {row}"
                );
            }
        }
        let forward = "sketch demo\n    line Edge = A -- \n    point A, C";
        assert_eq!(names(&index, forward, 1).unwrap(), ["C"]);
        index.replace_suffix(2, std::iter::empty());
        assert!(
            names(&index, "sketch demo\n    line Edge = A -- ", 1)
                .unwrap()
                .is_empty()
        );
    }
}

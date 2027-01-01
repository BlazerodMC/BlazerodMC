//! `CommandDispatcher.parseNodes`, with a stack instead of recursion, then the errors of
//! `Commands.getParseException` and `ContextChain.tryFlatten`.

use super::argument::Raw;
use super::reader::{Reader, SPACE, SyntaxError};
use super::tree::{Kind, NodeId, Redirect};
use super::{Tree, Value};

/// Work allowed to one parse: one unit per node tried, per unit read and per unit of the word
/// that opens a level. A line without ambiguous branches needs a few times its length. Only
/// ambiguous branches that repeat, where Brigadier is exponential, use it up: nothing more is
/// then tried.
fn budget(len: usize) -> usize {
    1_000_000 + 8 * len
}

/// One step of the chosen path: a node read, or the entry into the target of a redirect
/// (`enter`, start of a new context).
#[derive(Debug)]
pub(super) struct Entry {
    pub node: NodeId,
    pub start: usize,
    pub end: usize,
    pub enter: bool,
    value: Option<Raw>,
}

impl Entry {
    /// The advancement this step named.
    pub(super) fn advancement(&self) -> Option<&str> {
        match &self.value {
            Some(Raw::Value(Value::Advancement(name))) => Some(name),
            _ => None,
        }
    }

    /// The rank of the world clock this step named.
    pub(super) fn clock(&self) -> Option<usize> {
        match self.value {
            Some(Raw::Value(Value::Clock(clock))) => Some(clock),
            _ => None,
        }
    }
}

/// The failures of one level: only a single failure is reported as is.
#[derive(Debug)]
enum Failures {
    None,
    One(SyntaxError),
    Many,
}

impl Failures {
    fn add(&mut self, error: SyntaxError) {
        *self = match self {
            Self::None => Self::One(error),
            _ => Self::Many,
        };
    }
}

/// `ParseResults` of a branch: its last step, its position and its failures.
struct Outcome {
    tail: Option<usize>,
    cursor: usize,
    failures: Failures,
}

/// A `parseNodes` call in progress.
struct Frame {
    node: NodeId,
    cursor: usize,
    tail: Option<usize>,
    /// Length of the next word.
    word: usize,
    /// Number of steps when it was opened: later ones only serve its result.
    mark: usize,
    /// The literal named by the next word: it alone is then tried.
    literal: Option<NodeId>,
    next: usize,
    best: Option<Outcome>,
    failures: Failures,
}

impl Frame {
    fn new<C>(
        tree: &Tree<C>,
        input: &[u16],
        node: NodeId,
        cursor: usize,
        steps: &[(Option<usize>, Entry)],
    ) -> Self {
        let word = input[cursor..].split(|&c| c == SPACE).next().unwrap_or(&[]);
        #[cfg(feature = "test-support")]
        super::reader::read::add(word.len());
        let children = tree.nodes[node].children.iter().copied();
        let literal = children
            .into_iter()
            .find(|&child| match &tree.nodes[child].kind {
                Kind::Literal(name) => name.encode_utf16().eq(word.iter().copied()),
                _ => false,
            });
        Self {
            node,
            cursor,
            // The last step, if any.
            tail: steps.len().checked_sub(1),
            mark: steps.len(),
            word: word.len(),
            literal,
            next: 0,
            best: None,
            failures: Failures::None,
        }
    }

    /// `getRelevantNodes`, one node at a time.
    fn candidate<C>(&mut self, tree: &Tree<C>) -> Option<NodeId> {
        if let Some(literal) = self.literal {
            self.next += 1;
            return (self.next == 1).then_some(literal);
        }
        let children = &tree.nodes[self.node].children;
        while let Some(&child) = children.get(self.next) {
            self.next += 1;
            if matches!(tree.nodes[child].kind, Kind::Argument(..)) {
                return Some(child);
            }
        }
        None
    }

    /// Keeps the first of the best branches: line read in full, then no failure.
    /// False if the branch is discarded.
    fn offer(&mut self, outcome: Outcome, len: usize) -> bool {
        let rank = |o: &Outcome| (o.cursor < len, !matches!(o.failures, Failures::None));
        let better = self
            .best
            .as_ref()
            .is_none_or(|best| rank(&outcome) < rank(best));
        if better {
            self.best = Some(outcome);
        }
        better
    }
}

/// A parsed line.
#[derive(Debug)]
pub struct Parsed<'t, C> {
    pub(super) tree: &'t Tree<C>,
    pub(super) input: Vec<u16>,
    pub(super) start: usize,
    pub(super) path: Vec<Entry>,
    cursor: usize,
    failures: Failures,
    /// Some branches were not tried, for lack of budget.
    cut: bool,
    pub(super) allow_selectors: bool,
}

/// One context of the chain: its arguments, then either the command (the last one) or the
/// redirect that leads to the next.
#[derive(Debug)]
pub struct Stage<'t, C> {
    pub arguments: Vec<(&'t str, Value)>,
    pub command: Option<&'t C>,
    pub modifier: Option<&'t C>,
    pub forks: bool,
}

impl<C> Tree<C> {
    /// Parses `line` from unit `start` (1 to skip a `/`), for a source of this operator level.
    pub fn parse(&self, line: &str, start: usize, level: u8) -> Parsed<'_, C> {
        let input: Vec<u16> = line.encode_utf16().collect();
        let start = start.min(input.len());
        let len = input.len();
        // Every step tried, each pointing to the previous one.
        let mut steps: Vec<(Option<usize>, Entry)> = Vec::new();
        let (mut work, budget, mut cut) = (0, budget(len), false);
        let mut frame = Frame::new(self, &input, Self::ROOT, start, &steps);
        work += frame.word;
        let mut parents = Vec::new();
        let outcome = loop {
            let mut candidate = frame.candidate(self);
            if candidate.is_some() && work >= budget {
                candidate = None;
                cut = true;
            }
            let Some(child) = candidate else {
                let outcome = frame.best.take().unwrap_or(Outcome {
                    tail: frame.tail,
                    cursor: frame.cursor,
                    failures: std::mem::replace(&mut frame.failures, Failures::None),
                });
                let Some(parent) = parents.pop() else {
                    break outcome;
                };
                let mark = std::mem::replace(&mut frame, parent).mark;
                // The steps of a discarded branch are given back: memory stays proportional to the
                // line.
                if !frame.offer(outcome, len) {
                    steps.truncate(mark);
                }
                continue;
            };
            let node = &self.nodes[child];
            if node.level > level {
                continue;
            }
            let mut reader = Reader {
                input: &input,
                cursor: frame.cursor,
            };
            let value = match &node.kind {
                Kind::Argument(_, kind) => kind.parse(&mut reader, level >= 2).map(Some),
                // The whole word is already the name.
                Kind::Literal(name) => {
                    reader.cursor += name.encode_utf16().count();
                    Ok(None)
                }
                Kind::Root => Ok(None),
            };
            let end = reader.cursor;
            work += 1 + end.saturating_sub(frame.cursor);
            let value = value.and_then(|value| match reader.peek() {
                Some(c) if c != SPACE => Err(SyntaxError::new("command.expected.separator", end)),
                _ => Ok(value),
            });
            let value = match value {
                Ok(value) => value,
                Err(error) => {
                    frame.failures.add(error);
                    continue;
                }
            };
            steps.push((
                frame.tail,
                Entry {
                    node: child,
                    start: frame.cursor,
                    end,
                    enter: false,
                    value,
                },
            ));
            let tail = Some(steps.len() - 1);
            let redirect = node.redirect.as_ref().map(|r| r.target);
            if len - end < if redirect.is_some() { 1 } else { 2 } {
                let failures = Failures::None;
                let leaf = Outcome {
                    tail,
                    cursor: end,
                    failures,
                };
                if !frame.offer(leaf, len) {
                    steps.pop();
                }
                continue;
            }
            match redirect {
                // The target's result is this level's result: the branches already tried are forgotten.
                Some(target) => {
                    let enter = Entry {
                        node: target,
                        start: end + 1,
                        end: end + 1,
                        enter: true,
                        value: None,
                    };
                    steps.push((tail, enter));
                    let mark = frame.mark;
                    frame = Frame::new(self, &input, target, end + 1, &steps);
                    frame.mark = mark;
                    work += frame.word;
                }
                None => {
                    let next = Frame::new(self, &input, child, end + 1, &steps);
                    work += next.word;
                    parents.push(std::mem::replace(&mut frame, next));
                }
            }
        };
        let mut path = Vec::new();
        let mut tail = outcome.tail;
        // Indices decrease: removing a step does not move its predecessors.
        while let Some(i) = tail {
            let (previous, entry) = steps.swap_remove(i);
            path.push(entry);
            tail = previous;
        }
        path.reverse();
        Parsed {
            tree: self,
            input,
            start,
            path,
            cursor: outcome.cursor,
            failures: outcome.failures,
            cut,
            allow_selectors: level >= 2,
        }
    }
}

impl<'t, C> Parsed<'t, C> {
    /// The last node read by the first context, what `/help <command>` describes.
    pub fn last_node(&self) -> Option<NodeId> {
        let first = self.path.iter().take_while(|e| !e.enter);
        first.last().map(|e| e.node)
    }

    /// The chain to execute, or the error vanilla shows.
    pub fn stages(&self) -> Result<Vec<Stage<'t, C>>, SyntaxError> {
        let stages = self.chain();
        if self.cut && stages.is_err() {
            // An untried branch might have matched: "unknown command" would be a lie.
            let error = SyntaxError::new("command.exception", self.cursor);
            return Err(error.arg("too many ambiguous branches"));
        }
        stages
    }

    fn chain(&self) -> Result<Vec<Stage<'t, C>>, SyntaxError> {
        let unknown = || SyntaxError::new("command.unknown.command", self.cursor);
        if self.cursor < self.input.len() {
            if let Failures::One(error) = &self.failures {
                return Err(error.clone());
            }
            // The range of the first context is empty if it read nothing.
            let mut first = self.path.iter().take_while(|e| !e.enter);
            return Err(if first.all(|e| e.end == self.start) {
                unknown()
            } else {
                SyntaxError::new("command.unknown.argument", self.cursor)
            });
        }
        let tree: &'t Tree<C> = self.tree;
        let empty = || Stage {
            arguments: Vec::new(),
            command: None,
            modifier: None,
            forks: false,
        };
        let mut stages = vec![empty()];
        // The redirect of the last node read, taken if the chain goes on.
        let mut redirect = None;
        for entry in &self.path {
            let Some(stage) = stages.last_mut() else {
                break;
            };
            if entry.enter {
                stage.command = None;
                let redirect: Option<&Redirect<C>> = redirect;
                stage.modifier = redirect.and_then(|r| r.modifier.as_ref());
                stage.forks = redirect.is_some_and(|r| r.forks);
                stages.push(empty());
                continue;
            }
            let node = &tree.nodes[entry.node];
            stage.command = node.command.as_ref();
            redirect = node.redirect.as_ref();
            let (Kind::Argument(name, _), Some(value)) = (&node.kind, &entry.value) else {
                continue;
            };
            let value = match value {
                Raw::Value(value) => value.clone(),
                Raw::Slice => {
                    let text = &self.input[entry.start..entry.end];
                    Value::String(String::from_utf16_lossy(text))
                }
            };
            match stage.arguments.iter_mut().find(|(known, _)| known == name) {
                Some(argument) => argument.1 = value,
                None => stage.arguments.push((name, value)),
            }
        }
        match stages.last() {
            Some(last) if last.command.is_some() => Ok(stages),
            _ => Err(unknown()),
        }
    }
}

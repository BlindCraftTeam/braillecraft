//! Edit, Undo and Edit, Redo (spec B46): what each edit changed, not copies of the document. A step holds the text
//! taken out (with its codes) and the length of the text put in, the caret and selection to go back to, and the
//! style list when the edit changed it. Undoing a step turns it round in place, so the same record redoes it.
//!
//! What one step holds: a run of characters typed one after another, however long and with its spaces; the
//! Backspaces after a run together with what is typed next; each other key; each menu command, whatever it changes.
//! A run ends at a key that moves the caret, at Enter, Tab or Delete, and at a menu command; a mouse click does not
//! end it, but typing at another place starts a new one.

use crate::doctext::{Hunk, Shown};
use crate::editor::Editor;
use std::collections::VecDeque;

/// The number of steps kept for a document; the oldest goes first.
pub const STEPS: usize = 100;

/// What an edit was, for the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A character typed (over the selection when there is one).
    Typed,
    /// Text an input method put in place of what it had put in before, while a character is being composed.
    Composed,
    /// The Backspace key.
    Backspace,
    /// Anything else.
    Other,
}

/// One change of the text, as what takes it back: the pieces to put in, in order and not overlapping.
pub type Change = Vec<Hunk>;

#[derive(Debug, Clone)]
struct Step<S> {
    /// The changes in the order they were made (each undoes one, last first).
    changes: Vec<Change>,
    /// The style list to go back to, when the step changed it.
    styles: Option<S>,
    /// The caret and the anchor to go back to.
    caret: usize,
    anchor: usize,
}

/// The steps of one document. `S` is its style list.
#[derive(Debug, Clone)]
pub struct History<S> {
    undo: VecDeque<Step<S>>,
    redo: Vec<Step<S>>,
    /// The last step is a run that typing can go on with: Typed or Backspace, by its last change.
    open: Option<Kind>,
    /// How many commands are running (`begin`), and whether the running one has made its step.
    depth: usize,
    made: bool,
    /// The caret and anchor when the running command started, until it makes its first step.
    start: Option<(usize, usize)>,
}

impl<S> Default for History<S> {
    fn default() -> Self {
        History { undo: VecDeque::new(), redo: Vec::new(), open: None, depth: 0, made: false, start: None }
    }
}

/// `next` made right after `last`, as one change; false (and nothing changed) when they do not join: text typed
/// right after the text `last` put in, text an input method put in place of its end, or text taken out just before
/// the place where `last` took text out.
fn joined(last: &mut Change, next: &Change, kind: Kind) -> bool {
    let ([l], [n]) = (last.as_mut_slice(), next.as_slice()) else { return false };
    let gone = n.put.text.chars().count();
    match kind {
        Kind::Typed if gone == 0 && l.at + l.len == n.at => {
            l.len += n.len;
            true
        }
        Kind::Composed if n.at >= l.at && n.at + gone == l.at + l.len => {
            l.len = n.at + n.len - l.at;
            true
        }
        Kind::Backspace if l.len == 0 && n.len == 0 && n.at + gone == l.at => {
            let mut put = n.put.clone();
            put.push(&l.put);
            *l = Hunk { at: n.at, len: 0, put };
            true
        }
        _ => false,
    }
}

impl<S> History<S> {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Ends the typing run: what is typed next is a step of its own.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// A command starts, the caret and anchor as given: all it changes until `end` is one step.
    pub fn begin(&mut self, caret: usize, anchor: usize) {
        self.close();
        if self.depth == 0 {
            self.made = false;
            self.start = Some((caret, anchor));
        }
        self.depth += 1;
    }

    pub fn end(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        self.start = None;
        self.close();
    }

    /// What the running command changes next is a step of its own (each single replacement of Edit, Replace).
    pub fn next_step(&mut self) {
        self.made = false;
        self.start = None;
    }

    /// Keeps an edit: `changes` as the editor logged them, `caret` and `anchor` as they were before it.
    pub fn record(&mut self, kind: Kind, changes: Vec<Change>, caret: usize, anchor: usize) {
        if changes.is_empty() {
            return;
        }
        self.redo.clear();
        if self.depth > 0 || kind == Kind::Other {
            self.open = None;
            if self.depth > 0 && self.made {
                if let Some(s) = self.undo.back_mut() {
                    s.changes.extend(changes);
                    return;
                }
            }
            self.made = true;
            let (caret, anchor) = self.start.take().unwrap_or((caret, anchor));
            self.push(Step { changes, styles: None, caret, anchor });
            return;
        }
        let was = self.open;
        self.open = Some(if kind == Kind::Backspace { Kind::Backspace } else { Kind::Typed });
        if let (Some(was), Some(step)) = (was, self.undo.back_mut()) {
            // Text typed after Backspaces belongs to their step, wherever it is typed; so do more Backspaces.
            // Backspace after typed text starts a step.
            if was == Kind::Backspace || kind != Kind::Backspace {
                let join = match (&changes[..], step.changes.last_mut()) {
                    ([one], Some(last)) => joined(last, one, kind),
                    _ => false,
                };
                if join {
                    return;
                }
                if was == Kind::Backspace {
                    step.changes.extend(changes);
                    return;
                }
            }
        }
        self.push(Step { changes, styles: None, caret, anchor });
    }

    /// Keeps the style list as it is before a command changes it.
    pub fn record_styles(&mut self, styles: S, caret: usize, anchor: usize) {
        self.redo.clear();
        self.open = None;
        if self.depth > 0 && self.made {
            if let Some(s) = self.undo.back_mut() {
                s.styles.get_or_insert(styles);
                return;
            }
        }
        self.made = true;
        let (caret, anchor) = self.start.take().unwrap_or((caret, anchor));
        self.push(Step { changes: Vec::new(), styles: Some(styles), caret, anchor });
    }

    fn push(&mut self, step: Step<S>) {
        self.undo.push_back(step);
        if self.undo.len() > STEPS {
            self.undo.pop_front();
        }
    }

    /// Takes the last step back (or, with `redo`, does the last one taken back again) by `apply`, which gets the
    /// step's changes, applies them last first, and answers what takes each back, in the order it applied them. The
    /// caret and anchor to show; `caret` and `anchor` are the ones now. None when there is no step.
    fn turn(&mut self, redo: bool, styles: &mut S, caret: usize, anchor: usize, apply: impl FnOnce(Vec<Change>) -> Vec<Change>) -> Option<(usize, usize)> {
        self.close();
        self.made = false;
        let mut step = if redo { self.redo.pop() } else { self.undo.pop_back() }?;
        let place = (step.caret, step.anchor);
        step.changes = apply(step.changes);
        if let Some(s) = &mut step.styles {
            std::mem::swap(s, styles);
        }
        (step.caret, step.anchor) = (caret, anchor);
        if redo {
            self.undo.push_back(step);
        } else {
            self.redo.push(step);
        }
        Some(place)
    }

    /// Edit, Undo (or Redo with `redo`) on the document in `ed` with the style list `styles`: the text, the styles,
    /// the caret and the selection. False when there is no step.
    pub fn turn_editor(&mut self, redo: bool, ed: &mut Editor, styles: &mut S) -> bool {
        let Some((caret, anchor)) = self.turn(redo, styles, ed.caret, ed.anchor, |c| ed.take_back(c)) else { return false };
        ed.select(anchor, caret);
        true
    }

    /// As `turn_editor` on a text alone. The place to show (caret, anchor) and the changed stretch: its start, its
    /// end in the text before and its end in the text after (None when the step changed only the styles).
    pub fn turn_text(&mut self, redo: bool, doc: &mut Shown, styles: &mut S, caret: usize, anchor: usize) -> Option<((usize, usize), Option<Stretch>)> {
        let mut stretch = None;
        let place = self.turn(redo, styles, caret, anchor, |c| {
            let (back, s) = take_back(doc, c);
            stretch = s;
            back
        })?;
        Some((place, stretch))
    }

    /// Every text the steps hold made anew by `change`, which keeps its length and its codes' places (a braille
    /// document's cells shown in another encoding).
    pub fn change_texts(&mut self, mut change: impl FnMut(&Shown) -> Shown) {
        for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            for h in step.changes.iter_mut().flatten() {
                h.put = change(&h.put);
            }
        }
    }
}

/// A changed stretch of a text: where it starts, where it ended before and where it ends now.
pub type Stretch = (usize, usize, usize);

/// Applies `changes` to `doc`, last first; what takes each back, in the order applied, and the stretch they
/// changed together.
pub(crate) fn take_back(doc: &mut Shown, changes: Vec<Change>) -> (Vec<Change>, Option<Stretch>) {
    let mut whole: Option<Stretch> = None;
    let mut out = Vec::with_capacity(changes.len());
    for c in changes.iter().rev() {
        let (new, back) = doc.splice(c);
        *doc = new;
        if let Some((from, old_to, new_to)) = stretch_of(&back) {
            whole = Some(match whole {
                None => (from, old_to, new_to),
                Some((f, o, n)) => {
                    let end = n.max(old_to);
                    (f.min(from), o + (end - n), end + new_to - old_to)
                }
            });
        }
        out.push(back);
    }
    (out, whole)
}

/// The stretch a change made, from what takes it back.
pub(crate) fn stretch_of(back: &[Hunk]) -> Option<Stretch> {
    let from = back.first()?.at;
    let last = back.last()?;
    let new_to = last.at + last.len;
    let (put, gone) = back.iter().fold((0, 0), |(p, g), h| (p + h.len, g + h.put.text.chars().count()));
    Some((from, new_to + gone - put, new_to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Layout;

    type Styles = Vec<&'static str>;

    struct Doc {
        ed: Editor,
        h: History<Styles>,
        styles: Styles,
    }

    impl Doc {
        fn new(text: &str) -> Doc {
            Doc { ed: Editor::new(Shown::marked(text), Layout::print(80, 50), None, false, 65), h: History::default(), styles: vec!["a"] }
        }

        fn edit(&mut self, kind: Kind, change: impl FnOnce(&mut Editor)) {
            let (caret, anchor) = (self.ed.caret, self.ed.anchor);
            change(&mut self.ed);
            let log = std::mem::take(&mut self.ed.log);
            self.h.record(kind, log, caret, anchor);
        }

        fn typed(&mut self, text: &str) {
            for c in text.chars() {
                self.edit(Kind::Typed, |e| {
                    e.insert(&Shown::plain(&c.to_string()));
                });
            }
        }

        fn back(&mut self) {
            self.edit(Kind::Backspace, |e| {
                e.backspace(false);
            });
        }

        fn undo(&mut self) -> String {
            assert!(self.h.turn_editor(false, &mut self.ed, &mut self.styles));
            self.check();
            self.ed.doc.text.clone()
        }

        fn redo(&mut self) -> String {
            assert!(self.h.turn_editor(true, &mut self.ed, &mut self.styles));
            self.check();
            self.ed.doc.text.clone()
        }

        /// The document laid out from the change on is the document laid out whole.
        fn check(&self) {
            let whole = Editor::new(self.ed.doc.clone(), self.ed.layout.clone(), None, false, 65);
            assert_eq!(whole.pages, self.ed.pages);
            assert_eq!(whole.len(), self.ed.len());
        }
    }

    #[test]
    fn typing_is_one_step_and_a_moved_caret_ends_it() {
        let mut d = Doc::new("");
        d.typed("one two");
        d.h.close();
        d.typed(" three");
        assert_eq!(d.undo(), "one two");
        assert_eq!(d.ed.caret, 7);
        assert_eq!(d.undo(), "");
        assert!(!d.h.can_undo());
        assert_eq!(d.redo(), "one two");
        assert_eq!(d.redo(), "one two three");
        assert!(!d.h.can_redo());
        // Typing at another place is a step of its own, without a key that ends the run.
        d.typed("x");
        d.ed.set_caret(0);
        d.typed("y");
        assert_eq!(d.undo(), "one two threex");
        assert_eq!(d.undo(), "one two three");
    }

    #[test]
    fn a_click_back_to_the_end_of_the_run_goes_on_with_it() {
        let mut d = Doc::new("");
        d.typed("ab");
        d.ed.set_caret(0);
        d.ed.set_caret(2);
        d.typed("c");
        assert_eq!(d.undo(), "");
    }

    #[test]
    fn backspaces_go_with_what_is_typed_next() {
        let mut d = Doc::new("");
        d.typed("abc");
        d.back();
        d.typed("d");
        assert_eq!(d.undo(), "abc");
        assert_eq!(d.undo(), "");
        assert_eq!(d.redo(), "abc");
        assert_eq!(d.redo(), "abd");
        // Backspaces alone are one step.
        d.back();
        d.back();
        assert_eq!(d.ed.doc.text, "a");
        assert_eq!(d.undo(), "abd");
    }

    #[test]
    fn the_selection_comes_back() {
        let mut d = Doc::new("one [ind5]two three");
        let two = d.ed.doc.text.find("two").unwrap();
        d.ed.select(two + 3, two);
        d.typed("2");
        assert_eq!(d.undo(), "one [ind5]two three");
        assert_eq!((d.ed.caret, d.ed.anchor), (two, two + 3));
        // Redo shows the place as it was when Undo was chosen.
        d.ed.set_caret(1);
        d.redo();
        d.undo();
        d.ed.set_caret(1);
        d.h.turn_editor(true, &mut d.ed, &mut d.styles);
        assert_eq!((d.ed.caret, d.ed.anchor), (two + 1, two + 1));
    }

    #[test]
    fn codes_come_back_as_codes_and_brackets_as_text() {
        let mut d = Doc::new("a[ind5]b[p]\nc");
        let was = d.ed.doc.clone();
        let len = d.ed.len();
        d.edit(Kind::Other, |e| {
            e.replace(0, len, &Shown::plain("[ind5]"));
        });
        assert!(d.ed.doc.codes.is_empty());
        d.undo();
        assert_eq!(d.ed.doc, was);
        d.redo();
        assert_eq!(d.ed.doc, Shown::plain("[ind5]"));
    }

    #[test]
    fn a_command_is_one_step_whatever_it_changes() {
        let mut d = Doc::new("abc");
        d.typed("x");
        d.h.begin(d.ed.caret, d.ed.anchor);
        for p in [0, 2, 4] {
            d.edit(Kind::Other, |e| {
                e.replace(p, p, &Shown::plain("-"));
            });
        }
        d.h.record_styles(d.styles.clone(), 0, 0);
        d.styles.push("b");
        d.h.record_styles(d.styles.clone(), 0, 0);
        d.styles.push("c");
        d.h.end();
        d.typed("y");
        d.undo();
        assert_eq!(d.styles.len(), 3);
        assert_eq!(d.undo(), "xabc");
        assert_eq!(d.styles, ["a"]);
        d.redo();
        assert_eq!(d.styles, ["a", "b", "c"]);
        // Each single replacement is a step.
        d.h.begin(d.ed.caret, d.ed.anchor);
        for p in [0, 1] {
            d.h.next_step();
            d.edit(Kind::Other, |e| {
                e.replace(p, p + 1, &Shown::plain("+"));
            });
        }
        d.h.end();
        assert_eq!(d.ed.doc.text, "++-a-bc");
        d.undo();
        assert!(d.ed.doc.text.starts_with("+x"));
    }

    #[test]
    fn a_new_edit_ends_redo_and_nothing_else_does() {
        let mut d = Doc::new("");
        d.typed("ab");
        d.undo();
        d.h.close();
        assert!(d.h.can_redo());
        d.typed("c");
        assert!(!d.h.can_redo());
        assert_eq!(d.undo(), "");
    }

    #[test]
    fn a_hundred_steps_are_kept() {
        let mut d = Doc::new("");
        for _ in 0..130 {
            d.edit(Kind::Other, |e| {
                e.insert(&Shown::plain("x"));
            });
        }
        let mut n = 0;
        while d.h.turn_editor(false, &mut d.ed, &mut d.styles) {
            n += 1;
        }
        assert_eq!((n, d.ed.len()), (STEPS, 30));
    }

    #[test]
    fn a_whole_document_put_in_keeps_only_what_changed() {
        let text = "[p]\nThe quick brown fox jumps over the lazy dog, and the dog sleeps on. ".repeat(50);
        let mut d = Doc::new(&text);
        let was = d.ed.doc.clone();
        let new = Shown::marked(&text.replace("fox", "[bb]cat[bc]"));
        d.edit(Kind::Other, |e| e.put_doc(&new));
        assert_eq!(d.ed.doc, new);
        d.check();
        let held: usize = d.h.undo[0].changes.iter().flatten().map(|h| h.put.text.len()).sum();
        assert!(held <= 50 * 3, "{held}");
        d.undo();
        assert_eq!(d.ed.doc, was);
        d.redo();
        assert_eq!(d.ed.doc, new);
    }

    #[test]
    fn composed_text_stays_in_its_run() {
        let mut d = Doc::new("");
        d.typed("a");
        for (from, s) in [(1, "k"), (1, "か"), (2, "n"), (1, "漢")] {
            d.edit(Kind::Composed, |e| {
                let len = e.len();
                e.replace(from, len, &Shown::plain(s));
            });
        }
        d.typed("b");
        assert_eq!(d.ed.doc.text, "a漢b");
        assert_eq!(d.undo(), "");
        assert_eq!(d.redo(), "a漢b");
    }
}

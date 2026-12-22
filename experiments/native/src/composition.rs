// Cocoa and IMM refer to UTF-16 offsets in the *displayed* editing client.
// The underlying selection and undo stack stay intact until commit.
use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
pub(super) struct Mark {
    pub value: String,
    pub range: Range<u32>,
    pub pos: Pos,
    pub caret: u32,
    pub anchor: u32,
}
pub(super) fn snap_text(text: &str, at: u32) -> u32 {
    let mut n = 0;
    for g in text.graphemes(true) {
        let next = n + units(g);
        if at < next {
            break;
        }
        n = next
    }
    n
}
impl Wn {
    pub(crate) fn client_pos(&self) -> Pos {
        self.mark.as_ref().map_or(self.d.pos, |m| m.pos)
    }
    fn replacement(&self, at: Pos, start: i32, len: i32) -> Range<u32> {
        let d = &self.d;
        let cell = &d.blocks[at.b].cells[at.c];
        if d.origin.is_some() {
            return at.u..units(&cell.s);
        }
        if start < 0 {
            return self
                .mark
                .as_ref()
                .map_or_else(|| at.range(), |m| m.range.clone());
        }
        let map = |u: u32, end: bool| {
            let Some(m) = &self.mark else { return u };
            let last = m.range.start + units(&m.value);
            if u < m.range.start {
                u
            } else if u >= last {
                m.range.end.saturating_add(u - last)
            } else if end {
                m.range.end
            } else {
                m.range.start
            }
        };
        let lo = start as u32;
        let hi = lo.saturating_add(len.max(0) as u32);
        let left = cell.snap(map(lo, false));
        let last = map(hi, true);
        let mut right = cell.snap(last);
        if last > right && hi > lo {
            right = cell.step(right, true)
        }
        left..right.max(left)
    }
    pub(super) fn compose(&mut self, text: &str, start: i32, len: i32, caret: i32) {
        if text.is_empty() {
            self.mark = None;
            return;
        }
        let pos = if self.d.origin.is_some() {
            self.d.bounds().0
        } else {
            self.d.pos
        };
        let range = self.replacement(pos, start, len);
        let caret = snap_text(text, caret.max(0) as u32);
        self.mark = Some(Mark {
            value: text.to_owned(),
            range,
            pos,
            anchor: caret,
            caret,
        });
        self.d.follow = true;
    }
    pub(super) fn commit_range(&mut self, start: i32, len: i32) -> bool {
        let marked = self.mark.is_some();
        if self.d.origin.is_none() && (marked || start >= 0) {
            let r = self.replacement(self.d.pos, start, len);
            // Preserve a backwards selection in the undo transaction.
            if self.d.pos.range() != r {
                self.d.pos.anchor = r.start;
                self.d.pos.u = r.end;
            }
        }
        self.mark = None;
        marked
    }
}

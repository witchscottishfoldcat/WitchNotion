//! WitchNotion: keep one document, input connection and undo stack. Only
//! materialize wrappers and glyph geometry for the viewport and its margins.
use gpdoc_core::{DocPos, Document, Node};
use gpui::{Pixels, ScrollHandle, point, px};
use std::ops::Range;

#[derive(Default)]
pub(crate) struct Viewport {
    snapshot: Option<Node>,
    positions: Vec<usize>,
    heights: Vec<f32>,
    prefix: Vec<f32>,
    mounted: Range<usize>,
    anchor: usize,
    changed: bool,
}

fn estimate(node: &Node) -> f32 {
    match node.kind() {
        "heading" => 53.,
        "image" => {
            node.attrs
                .get("height")
                .and_then(|v| v.as_u64())
                .unwrap_or(180) as f32
                + 13.
        }
        "table" => node.child_count() as f32 * 46. + 24.,
        "bulletList" | "orderedList" | "taskList" => node.child_count() as f32 * 32. + 22.,
        "blockquote" => 62.,
        "horizontalRule" => 27.,
        "codeBlock" => 102.,
        _ => 40.,
    }
}

impl Viewport {
    fn reindex(&mut self, doc: &Document) {
        if self.snapshot.as_ref().is_some_and(|n| n.ptr_eq(doc.root())) {
            return;
        }
        let nodes = doc.blocks();
        // Retain measured sizes across an insert, deletion or move. A modified
        // node can use the old height until we prepaint its replacement.
        let old = self.snapshot.as_ref();
        let prefix = old.map_or(0, |r| {
            (0..nodes.len().min(r.child_count()))
                .take_while(|&i| r.child(i).ptr_eq(&nodes[i]))
                .count()
        });
        let suffix = old.map_or(0, |r| {
            (0..nodes.len().min(r.child_count()) - prefix)
                .take_while(|&i| {
                    r.child(r.child_count() - 1 - i)
                        .ptr_eq(&nodes[nodes.len() - 1 - i])
                })
                .count()
        });
        let end = self.heights.len() - suffix;
        if end - prefix != nodes.len() - suffix - prefix {
            self.heights.splice(
                prefix..end,
                nodes[prefix..nodes.len() - suffix].iter().map(estimate),
            );
        }
        self.positions.clear();
        self.positions.push(0);
        let mut position = 0;
        for node in nodes {
            position += node.size();
            self.positions.push(position)
        }
        self.snapshot = Some(doc.root().clone());
        self.rebuild_heights();
    }
    fn rebuild_heights(&mut self) {
        self.prefix.clear();
        self.prefix.push(0.);
        let mut total = 0.;
        for &height in &self.heights {
            total += height;
            self.prefix.push(total)
        }
    }
    fn index_at(&self, y: f32) -> usize {
        self.prefix
            .partition_point(|&top| top <= y)
            .saturating_sub(1)
            .min(self.heights.len().saturating_sub(1))
    }
    pub(crate) fn top(&self) -> usize {
        self.anchor
    }
    pub(crate) fn len(&self) -> usize {
        self.mounted.len()
    }
    pub(crate) fn jump(&mut self, doc: &Document, block: usize, scroll: &ScrollHandle) {
        self.reindex(doc);
        if self.heights.is_empty() {
            return;
        }
        let index = block.min(self.heights.len() - 1);
        let y = self.prefix[index].min(f32::from(scroll.max_offset().y));
        scroll.set_offset(point(px(0.), px(-y)));
    }
    pub(crate) fn range(
        &mut self,
        doc: &Document,
        scroll: &ScrollHandle,
        caret: Option<DocPos>,
        active: bool,
    ) -> (Range<DocPos>, Pixels, Pixels) {
        self.reindex(doc);
        let n = self.heights.len();
        let mut y = -f32::from(scroll.offset().y);
        let h = f32::from(scroll.bounds().size.height).max(800.);
        if active && let Some(pos) = caret {
            let target = self
                .positions
                .partition_point(|&p| p <= pos.0)
                .saturating_sub(1)
                .min(n.saturating_sub(1));
            let start = self.prefix[target];
            if start > y + h + 300. || self.prefix[(target + 1).min(n)] < y - 300. {
                y = (start - 90.).clamp(0., f32::from(scroll.max_offset().y));
                scroll.set_offset(point(px(0.), px(-y)));
            }
        }
        self.anchor = self.index_at(y);
        let end = self.index_at(y + h);
        self.mounted = if n > 96 && active {
            self.anchor.saturating_sub(20)..(end + 25).min(n)
        } else {
            0..n
        };
        let a = self.mounted.start;
        let b = self.mounted.end;
        (
            DocPos(self.positions[a])..DocPos(self.positions[b]),
            px(self.prefix[a]),
            px(self.prefix[n] - self.prefix[b]),
        )
    }
    pub(crate) fn measure(&mut self, pos: DocPos, height: Pixels) {
        // Exclude inner list items, table cells, etc. They are measured as
        // part of their parent and their offsets remain document-global.
        let Ok(i) = self.positions.binary_search(&pos.0) else {
            return;
        };
        let Some(old) = self.heights.get_mut(i) else {
            return;
        };
        let measured = f32::from(height);
        if measured > 0. && (measured - *old).abs() > 0.25 {
            *old = measured;
            self.changed = true;
        }
    }
    pub(crate) fn commit(&mut self, scroll: &ScrollHandle) -> bool {
        if !std::mem::take(&mut self.changed) {
            return false;
        }
        let before = self.prefix[self.anchor];
        self.rebuild_heights();
        let shift = self.prefix[self.anchor] - before;
        let old = scroll.offset();
        if shift.abs() > 0.25 && old.y < px(0.) {
            scroll.set_offset(point(old.x, (old.y - px(shift)).min(px(0.))));
        }
        true
    }
}

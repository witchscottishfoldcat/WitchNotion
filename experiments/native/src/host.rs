//! Experimental WitchUI window. The existing block engine owns the document,
//! layout and history. The host owns only the current visible display list.
use super::*;
use std::{borrow::Cow, collections::VecDeque};
use unicode_segmentation::UnicodeSegmentation;
use witchui::{
    accesskit as ax,
    widgets::{copy_text, paste_text},
    *,
};

#[cfg(all(feature = "local", target_os = "macos"))]
use crate::local::tiles::Tiles as DocumentLeaf;
#[cfg(not(all(feature = "local", target_os = "macos")))]
use witchui::document::DocumentLeaf;

pub struct Editor {
    pub(super) editor: Wn,
    leaf: DocumentLeaf,
    events: VecDeque<(Point, i32, bool)>,
    mouse: Point,
    pub(super) focused: bool,
}
impl Default for Editor {
    fn default() -> Self {
        Self::with_doc(Doc::new())
    }
}
impl Editor {
    pub(super) fn with_doc(d: Doc) -> Self {
        Self {
            editor: Wn::with_doc(d),
            leaf: DocumentLeaf::with_image(
                include_bytes!(concat!(env!("OUT_DIR"), "/image")),
                1120,
                164,
            ),
            events: VecDeque::new(),
            mouse: Point { x: -1., y: -1. },
            focused: false,
        }
    }
}
impl Editor {
    fn pass(&mut self, f: &Frame<'_>, at: Point, event: i32, shift: bool, record: bool) -> bool {
        let v = f.viewport();
        // Wn borrows the callback and all source slices synchronously.
        unsafe {
            self.leaf.pass(f, record, |ctx, paint| {
                wn_frame(
                    &mut self.editor,
                    ctx,
                    paint,
                    v.width,
                    v.height,
                    at.x,
                    at.y,
                    event,
                    i32::from(shift),
                ) != 0
            })
        }
    }
    fn key(&mut self, key: Key, m: Modifiers) -> Update {
        let e = &mut self.editor;
        if e.mark.is_some() {
            if key == Key::Escape {
                e.mark = None;
                return Update::Redraw;
            }
            return Update::Idle;
        }
        #[cfg(feature = "local")]
        if e.gutter > 0. && e.local_key(key, m) {
            return Update::Redraw;
        }
        let k = match key {
            Key::Left => {
                if m.command {
                    5
                } else {
                    1
                }
            }
            Key::Right => {
                if m.command {
                    6
                } else {
                    2
                }
            }
            Key::Up => 3,
            Key::Down => 4,
            Key::Home => 5,
            Key::End => 6,
            Key::Enter => 7,
            Key::Backspace => 8,
            Key::Delete => 9,
            Key::Escape => 16,
            Key::Tab => 17,
            Key::PageUp | Key::PageDown => {
                wn_scroll(e, if key == Key::PageUp { -540. } else { 540. });
                return Update::Redraw;
            }
            Key::Other(code) if m.command || m.control => {
                #[cfg(target_os = "macos")]
                let codes = [0, 8, 7, 9, 6, 16, 11, 34, 32, 40];
                #[cfg(target_os = "windows")]
                let codes = [65, 67, 88, 86, 90, 89, 66, 73, 85, 75];
                match codes.iter().position(|&c| c == code) {
                    Some(0) => 12,
                    Some(1 | 2) => {
                        if copy_text(&e.d.selected()) && code == codes[2] {
                            e.key(8, false)
                        }
                        return Update::Redraw;
                    }
                    Some(3) => {
                        let text = paste_text();
                        unsafe { rich::wn_paste(e, text.as_ptr(), text.len(), 0) };
                        return Update::Redraw;
                    }
                    Some(4) => {
                        if m.shift {
                            11
                        } else {
                            10
                        }
                    }
                    Some(5) => 11,
                    Some(6) => 13,
                    Some(7) => 14,
                    Some(8) => 19,
                    Some(9) => 27,
                    _ => return Update::Idle,
                }
            }
            _ => return Update::Idle,
        };
        e.key(k, m.shift);
        Update::Redraw
    }
    fn state(&self) -> TextState<'_> {
        let e = &self.editor;
        let info = wn_info(e);
        let p = e.client_pos();
        let mut value = Cow::Borrowed(e.d.blocks[p.b].cells[p.c].s.as_ref());
        let selected = info.anchor.min(info.head) as usize..info.anchor.max(info.head) as usize;
        let mut marked = None;
        if let Some(mark) = &e.mark {
            let r = &mark.range;
            let b = byte(&value, r.start)..byte(&value, r.end);
            value.to_mut().replace_range(b, &mark.value);
            marked = Some(info.marked as usize..(info.marked + info.marklen) as usize)
        }
        TextState {
            value,
            selected,
            marked,
        }
    }
    fn text(&mut self, edit: Ime<'_>) -> Update {
        let e = &mut self.editor;
        let (start, len) = edit.replace.map_or((-1, 0), |r| {
            (
                r.start.min(i32::MAX as usize) as i32,
                r.len().min(i32::MAX as usize) as i32,
            )
        });
        let caret = edit
            .preedit
            .as_ref()
            .map_or(0, |r| r.end.min(units(edit.text) as usize) as i32);
        e.input(
            edit.text,
            i32::from(edit.preedit.is_some()),
            start,
            len,
            caret,
        );
        if let Some(m) = &mut e.mark
            && let Some(r) = edit.preedit
        {
            m.anchor = composition::snap_text(&m.value, r.start.min(m.caret as usize) as u32);
        }
        Update::Redraw
    }
}
impl App for Editor {
    fn retained_planes(&self) -> bool {
        true
    }
    fn trim(&mut self) {
        self.leaf.trim();
        self.editor.formulas = Default::default();
        wn_release_text(&mut self.editor)
    }
    fn text_state(&self) -> Option<TextState<'_>> {
        Some(self.state())
    }
    fn ime(&mut self, edit: Ime<'_>) -> Update {
        self.text(edit)
    }
    fn event(&mut self, event: Event<'_>) -> Update {
        match event {
            Event::Focus(on) => {
                self.focused = on;
                if !on {
                    self.editor.mark = None;
                    self.editor.selecting = false;
                    self.editor.drag = None
                }
            }
            Event::Resize(_) => {}
            Event::Text(text) => {
                return self.text(Ime {
                    text,
                    preedit: None,
                    replace: None,
                });
            }
            Event::Compose(text) => {
                let n = units(text) as usize;
                return self.text(Ime {
                    text,
                    preedit: Some(n..n),
                    replace: None,
                });
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
            } => return self.key(key, modifiers),
            Event::Scroll { delta, .. } => wn_scroll(&mut self.editor, delta.y),
            Event::Pointer {
                phase,
                at,
                modifiers,
            } => {
                self.mouse = at;
                let action = match phase {
                    Pointer::Down => {
                        if modifiers.command || modifiers.control {
                            5
                        } else {
                            1
                        }
                    }
                    Pointer::Drag => 2,
                    Pointer::Up => 3,
                    Pointer::Cancel | Pointer::Leave => {
                        self.mouse = Point { x: -1., y: -1. };
                        if phase == Pointer::Cancel {
                            self.editor.selecting = false;
                            self.editor.drag = None;
                            self.editor.scroll_grab = None;
                            self.editor.resize = None
                        }
                        0
                    }
                    _ => 0,
                };
                #[cfg(feature = "local")]
                let action = if action == 1 && self.editor.gutter > 0. {
                    self.editor.d.end_run();
                    if modifiers.shift {
                        1
                    } else {
                        self.editor.flow.down(at)
                    }
                } else {
                    action
                };
                if action != 0 {
                    if action == 2 && self.events.back().is_some_and(|(_, a, _)| *a == 2) {
                        self.events.pop_back();
                    }
                    self.events.push_back((at, action, modifiers.shift));
                }
            }
            _ => return Update::Idle,
        }
        Update::Redraw
    }
    fn prepare(&mut self, f: &Frame<'_>) {
        #[cfg(all(feature = "local", target_os = "macos"))]
        {
            self.leaf.photos = self.editor.media.cache.clone();
        }
        while let Some((p, ev, shift)) = self.events.pop_front() {
            #[cfg(feature = "local")]
            let p = if ev == 2
                && self.editor.selecting
                && self.editor.boxes.is_none()
                && self.editor.resize.is_none()
            {
                self.editor.flow.drag_hit(p, self.editor.d.scroll)
            } else {
                p
            };
            self.pass(f, p, if ev >= 7 { 1 } else { ev }, shift, false);
            #[cfg(feature = "local")]
            if ev >= 7 {
                self.editor.multi_click(ev == 8)
            }
        }
        #[cfg(feature = "local")]
        if let Some((p, extend)) = self.editor.flow.vertical.take() {
            self.pass(f, p, 6, extend, false);
        }
        if self.pass(f, self.mouse, 4, false, true) {
            self.pass(f, self.mouse, 0, false, true);
        }
        #[cfg(feature = "local")]
        {
            self.editor.flow.scroll = self.editor.d.scroll;
        }
    }
    fn draw(&mut self, f: &mut Frame<'_>) {
        #[cfg(all(feature = "local", target_os = "macos"))]
        self.leaf.paint(f, self.focused, self.editor.d.scroll);
        #[cfg(not(all(feature = "local", target_os = "macos")))]
        self.leaf.paint(f, self.focused);
        let i = self.editor.info;
        f.caret(Rect::new(i.x, i.y, 1.5, i.h.max(18.)))
    }
    fn supports_accessibility(&self) -> bool {
        true
    }
    fn accessibility(&self, v: Viewport) -> Option<ax::TreeUpdate> {
        let mut tree = accessibility::root(v, "WitchNotion");
        let i = wn_info(&self.editor);
        let d = &self.editor.d;
        for (j, (x, w, label)) in ui::nav(v.width).into_iter().enumerate() {
            let id = ax::NodeId(10 + j as u64);
            let mut n = ax::Node::new(ax::Role::Button);
            n.set_label(label);
            n.add_action(ax::Action::Click);
            n.set_bounds(accessibility::bounds(Rect::new(x, 6., w, 38.), v.scale));
            tree.nodes[0].1.push_child(id);
            tree.nodes.push((id, n));
        }
        let mut active_bounds = Rect::new(0., 50., v.width, (v.height - 85.).max(0.));
        let visible = d
            .heights
            .visible(d.scroll - d.inset - 34., (v.height - 85.).max(0.));
        for j in visible {
            if d.heights.hidden(j) {
                continue;
            }
            let y = (84. + d.inset + d.heights.y(j) - d.scroll).max(50.);
            let bottom = (84. + d.inset + d.heights.y(j + 1) - d.scroll).min(v.height - 35.);
            if bottom <= y {
                continue;
            }
            let r = Rect::new(0., y, v.width, bottom - y);
            if j == self.editor.client_pos().b {
                active_bounds = r;
                continue;
            }
            let block = &d.blocks[j];
            let name = match block.kind {
                Kind::Picture => "图片".to_owned(),
                Kind::Rule => "分隔线".to_owned(),
                _ => block
                    .cells
                    .iter()
                    .take(block.count())
                    .map(|c| c.s.as_ref())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(256)
                    .collect(),
            };
            let id = ax::NodeId(100 + j as u64);
            let mut n = ax::Node::new(ax::Role::Button);
            n.set_label(format!("第 {} 块，{}", j + 1, name));
            n.add_action(ax::Action::Click);
            n.set_bounds(accessibility::bounds(r, v.scale));
            tree.nodes[0].1.push_child(id);
            tree.nodes.push((id, n));
        }
        let mut field = ax::Node::new(ax::Role::MultilineTextInput);
        let b = accessibility::bounds(active_bounds, v.scale);
        field.set_label(format!("文档，第 {} 块，共 {} 块", i.active, i.total));
        field.set_bounds(b);
        for a in [
            ax::Action::Focus,
            ax::Action::ScrollUp,
            ax::Action::ScrollDown,
        ] {
            field.add_action(a)
        }
        let run = accessibility::text_run(&mut field, ax::NodeId(2), self.state(), b);
        tree.focus = ax::NodeId(1);
        tree.nodes[0].1.push_child(tree.focus);
        tree.nodes.push((tree.focus, field));
        tree.nodes.push((ax::NodeId(2), run));
        Some(tree)
    }
    fn perform(&mut self, req: ax::ActionRequest) -> Update {
        if req.target_tree != ax::TreeId::ROOT {
            return Update::Idle;
        }
        let e = &mut self.editor;
        if req.action == ax::Action::Click {
            match req.target_node.0 {
                10 => e.key(10, false),
                11 => e.key(11, false),
                k @ 12..=15 => wn_jump(e, [1, 1000, 5000, usize::MAX][k as usize - 12]),
                k if k >= 100 && k - 100 < e.d.blocks.len() as u64 => wn_jump(e, k as usize - 99),
                _ => return Update::Idle,
            }
            return Update::Redraw;
        }
        if req.target_node != ax::NodeId(1) {
            return Update::Idle;
        }
        match (req.action, req.data) {
            (ax::Action::ScrollUp, _) => wn_scroll(e, -400.),
            (ax::Action::ScrollDown, _) => wn_scroll(e, 400.),
            (ax::Action::SetTextSelection, Some(ax::ActionData::SetTextSelection(s)))
                if s.anchor.node == ax::NodeId(2) && s.focus.node == ax::NodeId(2) =>
            {
                let at = |n: usize| e.d.cell().s.graphemes(true).take(n).map(units).sum();
                let a = at(s.anchor.character_index);
                let b = at(s.focus.character_index);
                e.mark = None;
                e.d.origin = None;
                e.d.pos.anchor = a;
                e.d.pos.u = b;
                e.d.follow = true;
            }
            (ax::Action::Focus, _) => e.d.follow = true,
            _ => return Update::Idle,
        }
        Update::Redraw
    }
}

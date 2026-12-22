// A single window clock drives only visible transitions. No timers for caret,
// scrolling or typing, and no retained documents or raster snapshots.
use super::*;
use std::time::Duration;
use witchui::motion::{Timeline, Transition, ease};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Track {
    Rail,
    Sheet,
    Shade,
    Popup,
    Selection,
    Hover(Hit),
    Press,
    Task,
    Tab,
    Switch(u8),
}
use Track::*;

#[derive(Default)]
pub(super) struct Motion {
    tracks: Timeline<Track>,
    previous: Option<Hit>,
    shade: f32,
}

#[derive(Clone, Copy)]
pub(super) struct State {
    collapsed: bool,
    page: Id,
    sheet: u8,
    popup: u8,
    hot: Hit,
    tab: Option<usize>,
    switches: [bool; 5],
}
fn hover_target(hit: Hit) -> Hit {
    match hit {
        Hit::More(id) | Hit::Action(id, _) => Hit::Row(id),
        #[cfg(feature = "markdown")]
        Hit::Markdown(_) => hit,
        Hit::Nav(_)
        | Hit::Search
        | Hit::New
        | Hit::Row(_)
        | Hit::Toggle
        | Hit::Backup
        | Hit::Image
        | Hit::Settings
        | Hit::Trash => hit,
        _ => Hit::None,
    }
}
impl Motion {
    pub fn running(&self) -> bool {
        !self.tracks.is_empty()
    }
    pub fn value(&self, key: Track, rest: f32) -> f32 {
        self.tracks.sample(key).map_or(rest, |s| s.value)
    }
    fn slide(&mut self, key: Track, from: f32, to: f32, ms: u64) {
        self.tracks
            .start(key, from, Transition::ease(ms, ease::cubic_out).to(to));
    }
    fn enter(&mut self, key: Track, ms: u64) {
        self.tracks.stop(key);
        self.slide(key, 0., 1., ms);
    }
    pub fn hot(&self, hit: Hit, hover: Hit) -> f32 {
        self.value(Hover(hit), f32::from(hover_target(hover) == hit))
    }
    pub fn rise(&self) -> f32 {
        ((1. - self.value(Sheet, 1.)) * 10.).round()
    }
    pub fn popup(&self) -> f32 {
        ((1. - self.value(Popup, 1.)) * 6.).round()
    }
    pub fn sheet(&self, mut rect: Rect) -> Rect {
        rect.y += self.rise();
        rect
    }
    pub fn darken(&self, amount: f32) -> f32 {
        amount * self.value(Shade, 1.)
    }
    pub fn paint_exit(&self, f: &mut Frame<'_>, closed: bool) {
        if closed && let Some(s) = self.tracks.sample(Shade) {
            let v = f.viewport();
            f.overlay(
                Rect::new(0., 0., v.width, v.height),
                0x18231d,
                s.value * self.shade,
            );
        }
    }
    // Keep at most two hover tracks even when crossing many adjacent rows.
    fn hover(&mut self, old: Hit, new: Hit) {
        if let Some(last) = self.previous.take()
            && last != new
        {
            self.tracks.stop(Hover(last));
        }
        if old != Hit::None {
            self.slide(Hover(old), 1., 0., 110);
            self.previous = Some(old);
        }
        if new != Hit::None {
            self.slide(Hover(new), 0., 1., 100);
        }
    }
    pub fn toggle_task(&mut self) {
        self.tracks.stop(Task);
        self.tracks.sequence(
            Task,
            0.,
            Transition::ease(62, ease::quad_out).to(1.),
            [Transition::ease(135, ease::cubic_out).to(0.)],
        );
    }
    pub fn selection(&self) -> Option<f32> {
        self.tracks.sample(Selection).map(|s| s.value)
    }
    pub fn hover_key(&self, hit: Hit) -> (Option<Hit>, u32, u32) {
        (
            self.previous,
            self.hot(hover_target(hit), hit).to_bits(),
            self.previous.map_or(0, |h| self.hot(h, hit).to_bits()),
        )
    }
    pub fn menu(&self, mut rect: Rect) -> Rect {
        rect.y += self.popup();
        rect
    }
    pub fn advance(&mut self, dt: Duration, reduce: bool) {
        self.tracks.advance(dt, reduce, |_| {});
        if !self.running() {
            self.previous = None
        }
    }
}
impl Workspace {
    pub(super) fn sheet_kind(&self) -> u8 {
        #[cfg(feature = "mdsync")]
        if self.sync_ui.open {
            return 3;
        }
        if self.settings.is_some() {
            return 2;
        }
        if let Some(p) = &self.panel {
            return 10 + p.kind();
        }
        0
    }
    pub(super) fn motion_state(&self) -> State {
        let e = &self.editor.editor;
        let popup = if self.menu.is_some() {
            1
        } else if self.interaction.menu() {
            2
        } else if self.choosing() {
            3
        } else if e.menu {
            4
        } else if !e.selecting
            && e.mark.is_none()
            && !e.title_focus
            && e.boxes.is_none()
            && e.editing_url.is_none()
            && (e.d.origin.is_some() || e.d.pos.u != e.d.pos.anchor)
        {
            5
        } else {
            0
        };
        let p = self.prefs;
        State {
            collapsed: self.collapsed,
            page: self.tree.active,
            sheet: self.sheet_kind(),
            popup,
            hot: hover_target(self.hover),
            tab: self.settings.as_ref().map(|p| p.tab),
            switches: [
                p.start_collapsed,
                !p.hide_count,
                !p.hide_keys,
                p.reduce_motion,
                p.minimal_header,
            ],
        }
    }
    pub(super) fn present_motion(&mut self) {
        self.editor.editor.gutter = self.gutter();
        let flow = &mut self.editor.editor.flow;
        if let Some((i, c, _)) = flow.task {
            flow.task = self.motion.tracks.sample(Task).map(|s| (i, c, s.value));
        }
        if let Some(p) = self.panel.as_mut() {
            p.rise = self.motion.rise()
        }
    }
    pub(super) fn transition(
        &mut self,
        before: State,
        ev: Option<Event<'_>>,
        update: Update,
    ) -> Update {
        if self.prefs.reduce_motion
            || matches!(
                ev,
                Some(Event::Closing | Event::Focus(false) | Event::Resize(_))
            )
        {
            self.motion.advance(Duration::ZERO, true);
            self.present_motion();
            return update;
        }
        let after = self.motion_state();
        let m = &mut self.motion;
        if before.collapsed != after.collapsed {
            let g = |c| if c { 1. } else { SIDE };
            m.slide(Rail, g(before.collapsed), g(after.collapsed), 195);
        }
        if before.sheet != after.sheet {
            if after.sheet != 0 {
                m.shade = match after.sheet {
                    2 => 0.23,
                    3 => 0.21,
                    _ => 0.16,
                };
                m.enter(Sheet, 165);
                if before.sheet == 0 {
                    m.slide(Shade, 0.15, 1., 150)
                }
            } else {
                m.tracks.stop(Sheet);
                m.slide(Shade, 1., 0., 115)
            }
        }
        if before.popup != after.popup {
            if after.popup == 0 {
                m.tracks.stop(Popup);
            } else {
                m.enter(Popup, 125)
            }
        }
        if before.hot != after.hot {
            m.hover(before.hot, after.hot)
        }
        if matches!(
            ev,
            Some(Event::Pointer {
                phase: Pointer::Down,
                ..
            })
        ) && after.hot == Hit::New
        {
            m.tracks.sequence(
                Press,
                0.,
                Transition::ease(65, ease::quad_out).to(1.),
                [Transition::ease(125, ease::cubic_out).to(0.)],
            );
        }
        if before.page != after.page {
            let row = |id| self.rows.iter().position(|r| r.0 == id).map(|i| i as f32);
            if let (Some(old), Some(new)) = (row(before.page), row(after.page))
                && (old - new).abs() <= 6.
            {
                m.slide(Selection, old, new, 158);
            } else {
                m.tracks.stop(Selection);
            }
        }
        if before.tab != after.tab {
            if let (Some(a), Some(b)) = (before.tab, after.tab) {
                m.slide(Tab, a as f32, b as f32, 155)
            } else {
                m.tracks.stop(Tab);
            }
        }
        for (i, (a, b)) in before.switches.into_iter().zip(after.switches).enumerate() {
            if a != b {
                m.slide(Switch(i as u8), f32::from(a), f32::from(b), 145)
            }
        }
        self.present_motion();
        update
    }
}

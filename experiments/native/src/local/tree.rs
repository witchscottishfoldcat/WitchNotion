use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub type Id = i64;
#[derive(Clone, Serialize, Deserialize)]
pub struct Page {
    pub id: Id,
    pub parent: Id,
    pub name: String,
    pub folded: bool,
    pub deleted: bool,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default = "middle")]
    pub crop: u8,
    #[serde(default)]
    pub position: (usize, usize, u32, f32),
}
fn middle() -> u8 {
    50
}
impl Page {
    pub fn inset(&self) -> f32 {
        88. + if self.icon.is_empty() { 0. } else { 48. }
            + if self.cover.is_empty() { 0. } else { 152. }
    }
    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            "无标题"
        } else {
            self.name.trim()
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Tree {
    pub pages: Vec<Page>,
    pub active: Id,
    next: Id,
}
impl Tree {
    #[cfg(feature = "markdown")]
    pub(super) fn empty() -> Self {
        Self {
            pages: Vec::new(),
            active: 1,
            next: 1,
        }
    }
    pub fn first() -> Self {
        let mut tree = Self {
            pages: vec![],
            active: 1,
            next: 1,
        };
        tree.add(
            0,
            if cfg!(wn_render_lab) {
                "中文渲染对照"
            } else if cfg!(wn_type_lab) {
                "中文排版对照"
            } else {
                "开始使用"
            }
            .into(),
        );
        tree.add(1, "我的第一篇笔记".into());
        tree.add(0, "万块编辑体验".into());
        tree
    }
    pub fn page(&self, id: Id) -> &Page {
        self.pages.iter().find(|p| p.id == id).expect("known page")
    }
    pub fn edit(&mut self, id: Id) -> &mut Page {
        self.pages
            .iter_mut()
            .find(|p| p.id == id)
            .expect("known page")
    }
    pub fn add(&mut self, parent: Id, name: String) -> Id {
        let id = self.next;
        self.next += 1;
        self.pages.push(Page {
            id,
            parent,
            name,
            folded: false,
            deleted: false,
            icon: String::new(),
            cover: String::new(),
            crop: 50,
            position: Default::default(),
        });
        self.reveal(id);
        id
    }
    pub fn validate(&self) -> bool {
        let parents: HashMap<_, _> = self.pages.iter().map(|p| (p.id, p.parent)).collect();
        if parents.len() != self.pages.len()
            || !parents.contains_key(&self.active)
            || self.next >= 1 << 60
        {
            return false;
        }
        let mut verified = HashSet::from([0]);
        let mut path = HashSet::new();
        for page in &self.pages {
            if page.id <= 0
                || page.id >= self.next
                || page.crop > 100
                || page.icon.len() > 128
                || page.cover.len() > 128
            {
                return false;
            }
            let mut id = page.id;
            while !verified.contains(&id) {
                if !path.insert(id) {
                    return false;
                }
                let Some(&parent) = parents.get(&id) else {
                    return false;
                };
                id = parent;
            }
            verified.extend(path.drain());
        }
        !self.hidden(self.active)
    }
    pub fn under(&self, mut id: Id, ancestor: Id) -> bool {
        for _ in 0..=self.pages.len() {
            if id == 0 {
                return false;
            }
            if id == ancestor {
                return true;
            }
            id = self.page(id).parent;
        }
        true
    }
    pub fn hidden(&self, mut id: Id) -> bool {
        while id != 0 {
            let p = self.page(id);
            if p.deleted {
                return true;
            }
            id = p.parent;
        }
        false
    }
    pub fn reveal(&mut self, id: Id) {
        let mut parent = self.page(id).parent;
        while parent != 0 {
            let p = self.edit(parent);
            p.folded = false;
            parent = p.parent;
        }
    }
    pub fn visible(&self, trash: bool) -> Vec<(Id, usize, bool)> {
        if trash {
            return self
                .pages
                .iter()
                .filter(|p| p.deleted)
                .map(|p| (p.id, 0, false))
                .collect();
        }
        let mut children: HashMap<Id, Vec<&Page>> = HashMap::new();
        for page in self.pages.iter().filter(|p| !p.deleted) {
            children.entry(page.parent).or_default().push(page);
        }
        let mut stack = vec![(0, 0, false)];
        let mut rows = Vec::new();
        while let Some((id, depth, folded)) = stack.pop() {
            if id != 0 {
                rows.push((id, depth - 1, children.contains_key(&id)));
                if folded {
                    continue;
                }
            }
            if let Some(items) = children.get(&id) {
                stack.extend(items.iter().rev().map(|p| (p.id, depth + 1, p.folded)));
            }
        }
        rows
    }
    pub fn move_to(&mut self, id: Id, parent: Id, before: Option<Id>) -> bool {
        if self.under(parent, id) || self.hidden(parent) || before == Some(id) {
            return false;
        }
        let from = self.pages.iter().position(|p| p.id == id).unwrap();
        let mut page = self.pages.remove(from);
        page.parent = parent;
        let at = self
            .pages
            .iter()
            .position(|p| Some(p.id) == before)
            .unwrap_or(self.pages.len());
        self.pages.insert(at, page);
        self.reveal(id);
        true
    }
    pub fn step(&mut self, id: Id, dir: isize) {
        let parent = self.page(id).parent;
        let siblings: Vec<_> = self
            .pages
            .iter()
            .enumerate()
            .filter(|(_, p)| p.parent == parent && !p.deleted)
            .map(|(i, _)| i)
            .collect();
        let from = siblings
            .iter()
            .position(|&i| self.pages[i].id == id)
            .unwrap();
        if let Some(&to) = siblings.get(from.wrapping_add_signed(dir)) {
            self.pages.swap(siblings[from], to)
        }
    }
    pub fn restore(&mut self, id: Id) {
        if self.hidden(self.page(id).parent) {
            self.edit(id).parent = 0
        }
        self.edit(id).deleted = false;
        self.reveal(id);
    }
}

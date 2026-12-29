//! Per-photo edit history. It is a tree: a change made from an old step starts a new branch.
use crate::{EditState, changes::same_setting};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Commit {
    pub parent: Option<u32>,
    pub label: String,
    pub edit: EditState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Commits made by one bulk action share this number, so they undo together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<i64>,
    /// The child that redo goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<u32>,
    /// When it was made, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
}
fn now() -> Option<u64> {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    t.ok().map(|t| t.as_secs())
}
/// A named line of edits, as a branch in git. It points to its latest step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub name: String,
    tip: u32,
}
impl Version {
    pub fn tip(&self) -> usize {
        self.tip as usize
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "HistoryFile")]
pub struct History {
    commits: Vec<Commit>,
    head: u32,
    versions: Vec<Version>,
    /// The version that new steps belong to.
    version: usize,
    /// The user went to an old step. The next change then starts a new version.
    #[serde(skip)]
    picked: bool,
}
/// Libraries from before versions have only the first two fields.
#[derive(Deserialize)]
struct HistoryFile {
    commits: Vec<Commit>,
    head: u32,
    #[serde(default)]
    versions: Vec<Version>,
    #[serde(default)]
    version: usize,
}
impl From<HistoryFile> for History {
    fn from(f: HistoryFile) -> Self {
        let mut h = Self {
            commits: f.commits,
            head: f.head,
            versions: f.versions,
            version: f.version,
            picked: false,
        };
        let n = h.commits.len() as u32;
        h.versions.retain(|v| v.tip < n);
        if h.versions.is_empty() {
            // Each end of the tree becomes a version.
            let ends = (0..n).filter(|i| !h.commits.iter().any(|c| c.parent == Some(*i)));
            for tip in ends.collect::<Vec<_>>() {
                let name = h.free_name();
                h.versions.push(Version { name, tip });
            }
            let mut end = h.head;
            while let Some(k) = h.commits.get(end as usize).and_then(|c| c.next) {
                end = k;
            }
            h.version = h.versions.iter().position(|v| v.tip == end).unwrap_or(0);
        }
        h.version = h.version.min(h.versions.len().saturating_sub(1));
        h
    }
}
impl Default for History {
    fn default() -> Self {
        Self {
            commits: vec![Commit {
                parent: None,
                label: "Original".into(),
                edit: EditState::default(),
                name: None,
                batch: None,
                next: None,
                at: None,
            }],
            head: 0,
            versions: vec![Version {
                name: "Version 1".into(),
                tip: 0,
            }],
            version: 0,
            picked: false,
        }
    }
}
impl History {
    pub fn commits(&self) -> &[Commit] {
        &self.commits
    }
    pub fn head(&self) -> usize {
        self.head as usize
    }
    pub fn head_commit(&self) -> &Commit {
        &self.commits[self.head()]
    }
    pub fn current(&self) -> &EditState {
        &self.head_commit().edit
    }
    /// True if the photo looks different from its first state. After a reset it does not.
    pub fn is_edited(&self) -> bool {
        *self.current() != self.commits[0].edit
    }
    /// Adds a step. Returns false if nothing changed.
    pub fn commit(
        &mut self,
        label: impl Into<String>,
        edit: EditState,
        batch: Option<i64>,
    ) -> bool {
        if edit == *self.current() {
            return false;
        }
        let id = self.commits.len() as u32;
        self.commits.push(Commit {
            parent: Some(self.head),
            label: label.into(),
            edit,
            name: None,
            batch,
            next: None,
            at: now(),
        });
        self.commits[self.head as usize].next = Some(id);
        let old = self.versions[self.version].tip != self.head;
        if self.picked && old {
            // From an old step that the user chose, the change goes into a version of its own.
            let name = self.free_name();
            self.versions.push(Version { name, tip: id });
            self.version = self.versions.len() - 1;
        } else {
            // After undo, the version continues from here. The undone steps stay in the tree.
            self.versions[self.version].tip = id;
        }
        self.picked = false;
        self.head = id;
        true
    }
    /// Adds a step, or updates the current one if it changed the same setting just before.
    /// So a slider that moves twenty times gives one step with the last value.
    pub fn commit_setting(&mut self, label: impl Into<String>, edit: EditState) -> bool {
        if edit == *self.current() {
            return false;
        }
        let h = self.head;
        let c = &self.commits[self.head()];
        let free = |c: &Commit| c.name.is_none() && c.batch.is_none();
        let alone = !self.commits.iter().any(|c| c.parent == Some(h));
        // Only the latest step of this version, and not one that another version also points to.
        let last = self.versions[self.version].tip == h
            && self.versions.iter().filter(|v| v.tip == h).count() == 1;
        let Some(p) = c.parent.filter(|_| free(c) && alone && last) else {
            return self.commit(label, edit, None);
        };
        let before = &self.commits[p as usize].edit;
        if !same_setting(before, &c.edit, &edit) {
            return self.commit(label, edit, None);
        }
        if edit == *before {
            // Back to where it was: nothing is left of this step.
            self.commits[p as usize].next = None;
            self.versions[self.version].tip = p;
            let mut keep = vec![true; self.commits.len()];
            keep[h as usize] = false;
            self.head = p;
            self.keep(&keep);
            return true;
        }
        let c = &mut self.commits[h as usize];
        (c.edit, c.label, c.at) = (edit, label.into(), now());
        self.picked = false;
        true
    }
    /// Joins repeated changes to one setting in a history from before `commit_setting`.
    /// The current state, named steps, forks and the ends of versions stay.
    pub fn tidy(&mut self) -> bool {
        let n = self.commits.len();
        let mut keep = vec![true; n];
        for c in 2..n {
            let Some(p) = self.commits[c].parent.map(|p| p as usize) else {
                continue;
            };
            let Some(g) = self.commits[p].parent else {
                continue;
            };
            let step = &self.commits[p];
            let children = self
                .commits
                .iter()
                .filter(|x| x.parent == Some(p as u32))
                .count();
            let fixed = step.name.is_some()
                || step.batch.is_some()
                || self.commits[c].batch.is_some()
                || children > 1
                || self.head() == p
                || self.versions.iter().any(|v| v.tip() == p);
            let first = &self.commits[g as usize].edit;
            if fixed || !same_setting(first, &step.edit, &self.commits[c].edit) {
                continue;
            }
            keep[p] = false;
            self.commits[c].parent = Some(g);
            let g = &mut self.commits[g as usize];
            if g.next == Some(p as u32) {
                g.next = Some(c as u32);
            }
        }
        let some = keep.contains(&false);
        if some {
            self.keep(&keep);
        }
        some
    }
    pub fn undo(&mut self) -> bool {
        let h = self.head;
        match self.commits[h as usize].parent {
            Some(p) => {
                self.commits[p as usize].next = Some(h);
                self.head = p;
                true
            }
            None => false,
        }
    }
    pub fn redo(&mut self) -> bool {
        match self.head_commit().next {
            Some(n) => {
                self.head = n;
                true
            }
            None => false,
        }
    }
    pub fn redo_commit(&self) -> Option<&Commit> {
        self.head_commit().next.map(|n| &self.commits[n as usize])
    }
    pub fn checkout(&mut self, id: usize) {
        if id < self.commits.len() {
            self.head = id as u32;
            let mut c = self.head;
            while let Some(p) = self.commits[c as usize].parent {
                self.commits[p as usize].next = Some(c);
                c = p;
            }
            if !self.is_in(self.version, id)
                && let Some(v) = (0..self.versions.len()).find(|v| self.is_in(*v, id))
            {
                self.version = v;
            }
            self.picked = true;
        }
    }
    pub fn versions(&self) -> &[Version] {
        &self.versions
    }
    pub fn version(&self) -> usize {
        self.version
    }
    /// True if a step is part of a version.
    pub fn is_in(&self, version: usize, step: usize) -> bool {
        let mut c = Some(self.versions[version].tip);
        while let Some(i) = c {
            if i as usize == step {
                return true;
            }
            c = self.commits[i as usize].parent;
        }
        false
    }
    fn free_name(&self) -> String {
        (1..)
            .map(|n| format!("Version {n}"))
            .find(|n| !self.versions.iter().any(|v| v.name == *n))
            .unwrap()
    }
    /// Starts a version from the current step and makes it the current one.
    pub fn add_version(&mut self) -> &str {
        let name = self.free_name();
        let tip = self.head;
        self.versions.push(Version { name, tip });
        self.version = self.versions.len() - 1;
        self.picked = false;
        &self.versions[self.version].name
    }
    /// Goes to the latest step of a version.
    pub fn switch(&mut self, version: usize) {
        if let Some(v) = self.versions.get(version) {
            let tip = v.tip();
            self.version = version;
            self.checkout(tip);
            self.picked = false;
        }
    }
    pub fn rename_version(&mut self, version: usize, name: &str) {
        if let Some(v) = self.versions.get_mut(version) {
            v.name = name.trim().into();
        }
    }
    /// Takes a version off the list. Its steps stay in the tree. The last version cannot go.
    pub fn remove_version(&mut self, version: usize) -> bool {
        if self.versions.len() < 2 || version >= self.versions.len() {
            return false;
        }
        self.versions.remove(version);
        if self.version == version {
            self.switch(version.min(self.versions.len() - 1));
        } else if self.version > version {
            self.version -= 1;
        }
        true
    }
    /// A history whose first state has some edits, such as the lens profile that the user wants on all photos.
    pub fn with_base(edit: EditState) -> Self {
        let mut h = Self::default();
        h.commits[0].edit = edit;
        h
    }
    /// True if nobody has edited this photo yet.
    pub fn is_new(&self) -> bool {
        self.commits.len() == 1
    }
    /// The first step of the branch that a step is on: everything after the last fork.
    /// `None` if the step is part of the current version.
    pub fn branch_start(&self, step: usize) -> Option<usize> {
        if step >= self.commits.len() || self.is_in(self.version, step) {
            return None;
        }
        let mut c = step;
        loop {
            let p = self.commits[c].parent? as usize;
            let children = self
                .commits
                .iter()
                .filter(|x| x.parent == Some(p as u32))
                .count();
            if children > 1 || self.is_in(self.version, p) {
                return Some(c);
            }
            c = p;
        }
    }
    /// Removes the branch of a step, back to the last fork, with all that grows from it.
    pub fn prune(&mut self, step: usize) -> bool {
        let Some(start) = self.branch_start(step) else {
            return false;
        };
        let mut keep = vec![true; self.commits.len()];
        for i in start..keep.len() {
            // A step always comes after the step that it grew from.
            let gone = self.commits[i].parent.is_some_and(|p| !keep[p as usize]);
            keep[i] = i != start && !gone;
        }
        self.keep(&keep);
        true
    }
    /// Removes everything that is not part of the current version.
    pub fn prune_others(&mut self) -> bool {
        let keep: Vec<bool> = (0..self.commits.len())
            .map(|i| self.is_in(self.version, i))
            .collect();
        let more = self.versions.len() > 1 || keep.contains(&false);
        let now = self.versions[self.version].clone();
        self.versions = vec![now];
        self.version = 0;
        self.keep(&keep);
        more
    }
    fn keep(&mut self, keep: &[bool]) {
        let mut new = vec![None; keep.len()];
        let mut n = 0u32;
        for (i, k) in keep.iter().enumerate() {
            if *k {
                new[i] = Some(n);
                n += 1;
            }
        }
        let to = |i: u32| new[i as usize];
        // The current step can be one that was undone. Then go to the latest step that stays.
        let tip = self.versions[self.version].tip;
        self.head = to(self.head).or(to(tip)).unwrap_or(0);
        let mut i = 0;
        self.commits.retain(|_| {
            i += 1;
            keep[i - 1]
        });
        for c in &mut self.commits {
            c.parent = c.parent.and_then(to);
            c.next = c.next.and_then(to);
        }
        let now = self.versions[self.version].name.clone();
        self.versions.retain_mut(|v| {
            let t = to(v.tip);
            v.tip = t.unwrap_or(0);
            t.is_some()
        });
        self.version = self
            .versions
            .iter()
            .position(|v| v.name == now)
            .unwrap_or(0);
        self.picked = false;
    }
    pub fn name_head(&mut self, name: Option<String>) {
        let h = self.head();
        self.commits[h].name = name;
    }
    /// True for each commit on the path from the root to the current step.
    pub fn on_path(&self) -> Vec<bool> {
        let mut v = vec![false; self.commits.len()];
        let mut c = Some(self.head);
        while let Some(i) = c {
            v[i as usize] = true;
            c = self.commits[i as usize].parent;
        }
        v
    }
    /// Column for each commit when the tree is drawn as a graph.
    pub fn lanes(&self) -> Vec<usize> {
        let (mut lane, mut used, mut max) = (
            vec![0; self.commits.len()],
            vec![false; self.commits.len()],
            0,
        );
        for (i, c) in self.commits.iter().enumerate() {
            if let Some(p) = c.parent {
                let p = p as usize;
                if used[p] {
                    max += 1;
                    lane[i] = max;
                } else {
                    used[p] = true;
                    lane[i] = lane[p];
                }
            }
        }
        lane
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Param;
    fn step(h: &mut History, p: Param, v: f32) {
        let e = h.current().clone().with(p, v);
        assert!(h.commit(p.spec().label, e, None));
    }
    #[test]
    fn branches_keep_old_work() {
        let mut h = History::default();
        step(&mut h, Param::Exposure, 1.0);
        step(&mut h, Param::Contrast, 20.0);
        assert!(h.undo());
        step(&mut h, Param::Shadows, 30.0);
        assert_eq!(h.commits().len(), 4);
        assert_eq!(h.lanes(), vec![0, 0, 0, 1]);
        assert_eq!(h.on_path(), vec![true, true, false, true]);
        assert_eq!(h.current().get(Param::Contrast), 0.0);
        h.checkout(2);
        assert_eq!(h.current().get(Param::Contrast), 20.0);
        assert!(h.undo() && h.undo() && !h.undo());
        assert!(h.redo() && h.redo() && !h.redo());
        assert_eq!(h.head(), 2);
    }
    #[test]
    fn versions_are_separate_lines_of_edits() {
        let mut h = History::default();
        step(&mut h, Param::Exposure, 1.0);
        step(&mut h, Param::Contrast, 20.0);
        // Undo and another change stay in the same version.
        assert!(h.undo());
        step(&mut h, Param::Contrast, 30.0);
        assert_eq!(h.versions().len(), 1);
        // A new version starts here. Both go on by themselves.
        assert_eq!(h.add_version(), "Version 2");
        step(&mut h, Param::Temp, 40.0);
        h.switch(0);
        assert_eq!(h.current().get(Param::Temp), 0.0);
        step(&mut h, Param::Temp, -40.0);
        h.switch(1);
        assert_eq!(h.current().get(Param::Temp), 40.0);
        // A change from an old step that the user picked makes a version too.
        h.checkout(1);
        step(&mut h, Param::Shadows, 10.0);
        assert_eq!((h.versions().len(), h.version()), (3, 2));
        h.rename_version(2, " Soft ");
        assert_eq!(h.versions()[2].name, "Soft");
        let j = serde_json::to_string(&h).unwrap();
        assert_eq!(serde_json::from_str::<History>(&j).unwrap(), h);
        assert!(h.remove_version(2));
        assert_eq!((h.version(), h.current().get(Param::Temp)), (1, 40.0));
        assert!(h.remove_version(0) && !h.remove_version(0));
        assert_eq!(h.current().get(Param::Temp), 40.0);
    }
    fn set(h: &mut History, p: Param, v: f32) {
        let e = h.current().clone().with(p, v);
        h.commit_setting(format!("{} {v}", p.spec().label), e);
    }
    fn labels(h: &History) -> Vec<&str> {
        h.commits().iter().map(|c| c.label.as_str()).collect()
    }
    #[test]
    fn one_setting_gives_one_step() {
        let mut h = History::default();
        for v in 1..=20 {
            set(&mut h, Param::Contrast, v as f32);
        }
        assert_eq!(labels(&h), ["Original", "Contrast 20"]);
        set(&mut h, Param::Exposure, 1.0);
        set(&mut h, Param::Contrast, 5.0);
        set(&mut h, Param::Contrast, 7.0);
        assert_eq!(
            labels(&h),
            ["Original", "Contrast 20", "Exposure 1", "Contrast 7"]
        );
        // One undo takes back all of the last contrast change.
        assert!(h.undo());
        assert_eq!(h.current().get(Param::Contrast), 20.0);
        assert!(h.redo());
        // Back to the value from before: the step goes away.
        set(&mut h, Param::Contrast, 20.0);
        assert_eq!(labels(&h), ["Original", "Contrast 20", "Exposure 1"]);
        assert_eq!((h.head(), h.versions()[0].tip()), (2, 2));
        assert!(h.undo() && h.redo() && !h.redo());
        // Named steps stay, and a new version starts with a step of its own.
        h.name_head(Some("Good".into()));
        set(&mut h, Param::Exposure, 2.0);
        assert_eq!(h.commits().len(), 4);
        h.add_version();
        set(&mut h, Param::Exposure, 3.0);
        set(&mut h, Param::Exposure, 3.5);
        assert_eq!(h.commits().len(), 5);
        h.switch(0);
        assert_eq!(h.current().get(Param::Exposure), 2.0);
    }
    #[test]
    fn masks_and_brush_strokes_are_separate_settings() {
        use crate::params::{Mask, MaskShape};
        let mut h = History::default();
        let mut e = EditState::default();
        for i in 0..2 {
            e.masks.push(Mask::new(MaskShape::Whole));
            assert!(h.commit_setting(format!("Add {i}"), e.clone()));
        }
        for (m, v) in [(0, 1.0), (0, 2.0), (1, 1.0), (1, 3.0)] {
            e.masks[m].adjust[0] = v;
            h.commit_setting(format!("Mask {m} {v}"), e.clone());
        }
        assert_eq!(
            labels(&h),
            ["Original", "Add 0", "Add 1", "Mask 0 2", "Mask 1 3"]
        );
        e.masks.push(Mask::new(MaskShape::Brush { dabs: vec![] }));
        h.commit_setting("Add brush", e.clone());
        for i in 0..3 {
            let MaskShape::Brush { dabs } = &mut e.masks[2].parts[0].shape else {
                panic!()
            };
            dabs.push([i as f32 * 0.1, 0.5, 0.1]);
            h.commit_setting("Paint", e.clone());
        }
        // Each stroke can be undone by itself.
        assert_eq!(h.commits().len(), 9);
    }
    #[test]
    fn tidy_joins_old_repeats_only() {
        let mut h = History::default();
        for v in [1.0, 2.0, 3.0] {
            step(&mut h, Param::Contrast, v); // 1 to 3
        }
        step(&mut h, Param::Temp, 5.0); // 4
        h.checkout(2);
        step(&mut h, Param::Shadows, 5.0); // 5, a fork at 2
        step(&mut h, Param::Shadows, 9.0); // 6
        let now = h.current().clone();
        assert!(h.tidy() && !h.tidy());
        // Contrast 1 and Shadows 5 go. Contrast 2 stays, because a version forks there.
        assert_eq!((h.commits().len(), h.versions().len()), (5, 2));
        assert_eq!(*h.current(), now);
        h.switch(0);
        assert_eq!(h.current().get(Param::Temp), 5.0);
        assert!(h.undo() && h.undo() && h.undo());
        assert_eq!(*h.current(), EditState::default());
        assert!(h.redo() && h.redo() && h.redo());
        assert_eq!(h.current().get(Param::Temp), 5.0);
    }
    #[test]
    fn pruning_keeps_shared_steps() {
        let mut h = History::default();
        step(&mut h, Param::Exposure, 1.0); // 1
        step(&mut h, Param::Contrast, 20.0); // 2
        h.checkout(1);
        step(&mut h, Param::Shadows, 5.0); // 3, version 2
        step(&mut h, Param::Shadows, 9.0); // 4
        h.checkout(3);
        step(&mut h, Param::Temp, 9.0); // 5, version 3
        h.switch(0);
        // Step 4 is alone after the fork at 3.
        assert_eq!(
            (h.branch_start(4), h.branch_start(3), h.branch_start(1)),
            (Some(4), Some(3), None)
        );
        let mut one = h.clone();
        assert!(one.prune(4) && !one.prune(1));
        assert_eq!((one.commits().len(), one.versions().len()), (5, 2));
        assert_eq!(one.current().get(Param::Contrast), 20.0);
        one.switch(1);
        assert_eq!(one.current().get(Param::Temp), 9.0);
        // The start of a branch takes all that grows from it.
        let mut all = h.clone();
        assert!(all.prune(3));
        assert_eq!((all.commits().len(), all.versions().len()), (3, 1));
        assert!(all.undo() && all.redo() && !all.redo());
        h.switch(2);
        assert!(h.prune_others() && !h.prune_others());
        assert_eq!((h.commits().len(), h.versions().len()), (4, 1));
        assert_eq!(h.current().get(Param::Temp), 9.0);
        assert_eq!(h.current().get(Param::Shadows), 5.0);
    }
    #[test]
    fn old_libraries_get_a_version_for_each_branch() {
        let c = |p: &str, next: &str| {
            format!(r#"{{"parent":{p},"label":"x","edit":{{}},"next":{next}}}"#)
        };
        let all = [c("null", "2"), c("0", "null"), c("0", "3"), c("2", "null")];
        let j = format!(r#"{{"commits":[{}],"head":2}}"#, all.join(","));
        let h: History = serde_json::from_str(&j).unwrap();
        let tips: Vec<usize> = h.versions().iter().map(|v| v.tip()).collect();
        assert_eq!((tips, h.version(), h.head()), (vec![1, 3], 1, 2));
    }
    #[test]
    fn no_change_makes_no_step() {
        let mut h = History::default();
        assert!(!h.commit("x", EditState::default(), None));
    }
}

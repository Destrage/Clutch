//! Picking clips for a new montage: the search, filters and order of the list, and what is
//! picked. Picks stay while a search or filter hides them.

use crate::clips::{ClipFilter, LibrarySort, filter_index};
use estream_clips::Clip;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

#[derive(Default)]
pub struct ClipPicker {
    pub search: String,
    /// The game and tag shown (`None` = all), by name.
    game: Option<String>,
    tag: Option<String>,
    /// 0 all, 1 automatic, 2 manual, 3 favorites.
    kind: usize,
    pub sort: LibrarySort,
    /// Lists only the picked clips. Goes off when nothing is picked any more.
    picked_only: bool,
    picked: HashSet<PathBuf>,
    /// The clip clicked last: where a Shift+click range starts.
    anchor: Option<PathBuf>,
    /// The clips shown, in order.
    visible: Vec<PathBuf>,
    /// What the library held at the last [`Self::list`].
    seen: u64,
}

/// What the page shows.
#[derive(Default)]
pub struct Listing {
    pub clips: Vec<(Clip, String)>,
    /// Every game and tag in use, without the "All …" entry, and the chosen index (0 = all).
    pub games: Vec<String>,
    pub game: usize,
    pub tags: Vec<String>,
    pub tag: usize,
    pub kind: usize,
    /// "12 of 84 clips" while something narrows the list, else "".
    pub matches: String,
    pub picked_only: bool,
}

/// Changes when a clip comes, goes or gets other details.
fn fingerprint(clips: &[Clip]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for c in clips {
        (&c.path, c.size, c.thumbnail.is_some()).hash(&mut h);
        let m = &c.meta;
        (&m.title, &m.game, &m.tags, m.favorite).hash(&mut h);
        m.duration.to_bits().hash(&mut h);
    }
    h.finish()
}

impl ClipPicker {
    /// A fresh picker in `sort` order with `picked` already in, listing just those (if any).
    pub fn new(sort: LibrarySort, picked: Vec<PathBuf>) -> Self {
        Self {
            sort,
            picked_only: !picked.is_empty(),
            picked: picked.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Whether the library changed since the last [`Self::list`].
    pub fn outdated(&self, clips: &[Clip]) -> bool {
        self.seen != fingerprint(clips)
    }

    /// The clips to show out of the library's (newest first) with the `games` and `tags` in
    /// use. Clips that are gone stop being picked.
    pub fn list(&mut self, clips: &[Clip], games: Vec<String>, tags: Vec<String>) -> Listing {
        self.seen = fingerprint(clips);
        self.picked.retain(|p| clips.iter().any(|c| c.path == *p));
        self.picked_only &= !self.picked.is_empty();
        let game = filter_index(&mut self.game, &games);
        let tag = filter_index(&mut self.tag, &tags);
        let filter = ClipFilter {
            search: &self.search,
            game: self.game.as_deref(),
            kind: self.kind,
            tag: self.tag.as_deref(),
        };
        let mut shown: Vec<(Clip, String)> = clips
            .iter()
            .filter(|c| !self.picked_only || self.picked.contains(&c.path))
            .map(|c| (c, c.meta.display_title()))
            .filter(|(c, title)| filter.matches(c, title))
            .map(|(c, title)| (c.clone(), title))
            .collect();
        self.sort.apply(&mut shown);
        let matches = if !clips.is_empty() && (self.picked_only || filter.narrows()) {
            format!("{} of {} clips", shown.len(), clips.len())
        } else {
            String::new()
        };
        self.visible = shown.iter().map(|(c, _)| c.path.clone()).collect();
        Listing {
            clips: shown,
            games,
            game,
            tags,
            tag,
            kind: self.kind,
            matches,
            picked_only: self.picked_only,
        }
    }

    pub fn is_picked(&self, path: &std::path::Path) -> bool {
        self.picked.contains(path)
    }

    pub fn count(&self) -> usize {
        self.picked.len()
    }

    /// A click on the clip at `index` of the list: picks it or takes it out. With Shift, picks
    /// everything from the clip clicked before to this one.
    pub fn click(&mut self, index: usize, shift: bool) {
        let Some(path) = self.visible.get(index).cloned() else {
            return;
        };
        let from = self
            .anchor
            .as_ref()
            .filter(|_| shift)
            .and_then(|a| self.visible.iter().position(|p| p == a));
        if let Some(from) = from {
            let range = from.min(index)..=from.max(index);
            self.picked.extend(self.visible[range].iter().cloned());
            return; // the first one stays the anchor
        }
        if !self.picked.remove(&path) {
            self.picked.insert(path.clone());
        }
        self.anchor = Some(path);
    }

    /// Picks every clip shown, besides the ones already picked.
    pub fn pick_shown(&mut self) {
        self.picked.extend(self.visible.iter().cloned());
    }

    pub fn clear_picks(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    pub fn show_picked_only(&mut self, on: bool) {
        self.picked_only = on;
    }

    /// `index` in the lists of [`Listing`], where 0 is "All …".
    pub fn choose_game(&mut self, index: usize, games: &[String]) {
        self.game = index.checked_sub(1).and_then(|i| games.get(i).cloned());
    }

    pub fn choose_tag(&mut self, index: usize, tags: &[String]) {
        self.tag = index.checked_sub(1).and_then(|i| tags.get(i).cloned());
    }

    pub fn choose_kind(&mut self, kind: usize) {
        self.kind = kind;
    }

    /// Lists every clip again. Picks stay.
    pub fn clear_filters(&mut self) {
        self.search.clear();
        self.game = None;
        self.tag = None;
        self.kind = 0;
        self.picked_only = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_clips::ClipMeta;

    fn clip(name: &str, game: &str, tag: &str) -> Clip {
        Clip {
            path: name.into(),
            meta: ClipMeta {
                title: Some(name.into()),
                game: Some(game.into()),
                tags: vec![tag.into()],
                duration: 10.0,
                ..Default::default()
            },
            size: 1,
            thumbnail: None,
        }
    }

    fn library() -> Vec<Clip> {
        vec![
            clip("d", "Apex", "funny"),
            clip("c", "Valorant", "ace"),
            clip("b", "Valorant", "funny"),
            clip("a", "Apex", "ace"),
        ]
    }

    /// Lists `clips` and returns the titles shown.
    fn show(p: &mut ClipPicker, clips: &[Clip]) -> String {
        let games = vec!["Apex".into(), "Valorant".into()];
        let tags = vec!["ace".into(), "funny".into()];
        let l = p.list(clips, games, tags);
        l.clips.into_iter().map(|(_, t)| t).collect()
    }

    fn picked(p: &ClipPicker) -> String {
        let mut v: Vec<_> = p.picked.iter().map(|p| p.to_string_lossy()).collect();
        v.sort();
        v.concat()
    }

    #[test]
    fn picks_are_gathered_over_searches() {
        let lib = library();
        let mut p = ClipPicker::default();
        assert_eq!(show(&mut p, &lib), "dcba");
        p.click(0, false);
        p.search = "valorant ace".into();
        assert_eq!(show(&mut p, &lib), "c");
        p.click(0, false);
        p.search = "nothing".into();
        assert_eq!(show(&mut p, &lib), "");
        assert_eq!(picked(&p), "cd");
        p.clear_filters();
        assert_eq!(show(&mut p, &lib), "dcba");
        assert_eq!(picked(&p), "cd");
        // Clicking again takes it out.
        p.click(0, false);
        assert_eq!(picked(&p), "c");
    }

    #[test]
    fn a_range_follows_the_order_shown() {
        let lib = library();
        let mut p = ClipPicker::new(LibrarySort::Title, Vec::new());
        assert_eq!(show(&mut p, &lib), "abcd");
        p.click(2, false);
        p.click(0, true);
        assert_eq!(picked(&p), "abc");
        // From the same clip the other way; earlier picks stay.
        p.click(3, true);
        assert_eq!(picked(&p), "abcd");
        // The clip clicked before is hidden: Shift+click is a plain click.
        p.clear_picks();
        p.click(0, false);
        p.choose_game(2, &["Apex".into(), "Valorant".into()]);
        assert_eq!(show(&mut p, &lib), "bc");
        p.click(1, true);
        assert_eq!(picked(&p), "ac");
    }

    #[test]
    fn pick_all_shown_keeps_earlier_picks() {
        let lib = library();
        let mut p = ClipPicker::default();
        show(&mut p, &lib);
        p.click(1, false);
        p.choose_tag(2, &["ace".into(), "funny".into()]);
        assert_eq!(show(&mut p, &lib), "db");
        p.pick_shown();
        assert_eq!(picked(&p), "bcd");
    }

    #[test]
    fn opened_with_clips_it_lists_only_those() {
        let lib = library();
        let mut p = ClipPicker::new(LibrarySort::Newest, vec!["a".into(), "c".into()]);
        let l = p.list(&lib, Vec::new(), Vec::new());
        assert_eq!((l.matches.as_str(), l.picked_only), ("2 of 4 clips", true));
        // Everything else is one click away, and the picks stay.
        p.clear_filters();
        assert_eq!(show(&mut p, &lib), "dcba");
        assert_eq!(picked(&p), "ac");
        // With nothing picked there is nothing to show only.
        p.show_picked_only(true);
        p.clear_picks();
        assert_eq!(show(&mut p, &lib), "dcba");
    }

    #[test]
    fn the_list_follows_the_library() {
        let mut lib = library();
        let mut p = ClipPicker::default();
        show(&mut p, &lib);
        p.pick_shown();
        assert!(!p.outdated(&lib));
        lib.remove(0);
        lib.push(clip("e", "Apex", "new"));
        assert!(p.outdated(&lib));
        assert_eq!(show(&mut p, &lib), "cbae");
        assert_eq!(picked(&p), "abc");
        lib[0].meta.title = Some("z".into());
        assert!(p.outdated(&lib));
    }
}

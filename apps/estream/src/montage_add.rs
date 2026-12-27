//! Adding clips to a montage that is already made: reads the picked files and puts them
//! after a clip or at the end, between the intro and the outro, as one undo step.

use estream_montage::MontageCommand;
use estream_montage::model::{Montage, Segment, Transition};
use estream_montage::scan::Highlight;
use std::path::{Path, PathBuf};

/// A clip (whole) or a highlight of a recording to add.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub source: PathBuf,
    /// Shown when the file can't be read.
    pub name: String,
    /// The part of the file, in seconds; `None` is all of it.
    pub range: Option<(f64, f64)>,
    pub events: Vec<f64>,
    /// When it happened, in seconds since 1970 (for the order).
    pub when: f64,
}

impl Part {
    pub fn highlight(source: &Path, h: &Highlight) -> Self {
        // A recording's file is last written when it ends; `measure` takes its length off.
        let ended = std::fs::metadata(source)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0.0, |d| d.as_secs_f64());
        Self {
            source: source.to_owned(),
            name: source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            range: Some((h.start, h.end)),
            events: h.events.clone(),
            when: ended + h.start,
        }
    }
}

/// Reads the length of every file with `duration` (slow: not for the UI thread). Returns the
/// parts ready to add, oldest first, and the names of the files that couldn't be read.
pub fn measure(
    parts: Vec<Part>,
    duration: impl Fn(&Path) -> Option<f64>,
) -> (Vec<Part>, Vec<String>) {
    let mut ready = Vec::new();
    let mut unreadable: Vec<String> = Vec::new();
    for mut part in parts {
        let length = duration(&part.source);
        match (part.range, length) {
            (_, None) => {
                if !unreadable.contains(&part.name) {
                    unreadable.push(part.name);
                }
                continue;
            }
            (Some(_), Some(length)) => part.when -= length,
            (None, Some(length)) => part.range = Some((0.0, length)),
        }
        ready.push(part);
    }
    ready.sort_by(|a, b| a.when.total_cmp(&b.when));
    (ready, unreadable)
}

/// The edit that adds measured `parts` after the segment with the id `after`, or at the end
/// (also when it is gone or the outro), and the index of the first one.
pub fn insert(
    montage: &mut Montage,
    parts: Vec<Part>,
    after: Option<u64>,
) -> Option<(MontageCommand, usize)> {
    montage.normalize();
    let content = montage.content();
    let first = after
        .and_then(|id| montage.segments.iter().position(|s| s.id == id))
        .map_or(content.end, |i| i + 1)
        .clamp(content.start, content.end);
    let commands: Vec<MontageCommand> = parts
        .into_iter()
        .filter_map(|p| p.range.map(|r| (p, r)))
        .enumerate()
        .map(|(n, (part, (start, end)))| MontageCommand::InsertSegment {
            index: first + n,
            segment: Segment {
                events: part
                    .events
                    .into_iter()
                    .filter(|e| (start..=end).contains(e))
                    .collect(),
                ..Segment::new(montage.new_id(), part.source, start, end)
            },
            transition: Transition::Cut,
        })
        .collect();
    (!commands.is_empty()).then_some((MontageCommand::Batch { commands }, first))
}

/// Whether the montage's content has a part of `source`, within `range` when given.
pub fn uses(montage: &Montage, source: &Path, range: Option<(f64, f64)>) -> bool {
    montage.segments[montage.content()].iter().any(|s| {
        s.source == source && range.is_none_or(|(start, end)| s.src_in < end && s.src_out > start)
    })
}

/// "Couldn't read “a”, “b” and 2 more" for the files left out.
pub fn left_out(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().take(3).map(|n| format!("“{n}”")).collect();
    let list = match names.len() {
        n if n > 3 => format!("{} and {} more", quoted.join(", "), n - 3),
        n if n > 1 => format!("{} and {}", quoted[..n - 1].join(", "), quoted[n - 1]),
        _ => quoted.join(""),
    };
    format!("Couldn't read {list}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_montage::History;
    use estream_montage::model::{Format, Role, Shape};
    use std::time::Instant;

    fn part(name: &str, when: f64) -> Part {
        Part {
            source: name.into(),
            name: name.into(),
            range: None,
            events: vec![1.0, 99.0],
            when,
        }
    }

    /// intro, a, b, outro with a crossfade on every cut.
    fn montage() -> Montage {
        let mut m = Montage::new("Test", Format::of_shape(Shape::Horizontal, 1080, 60));
        for (name, role) in [
            ("intro", Role::Intro),
            ("a", Role::Content),
            ("b", Role::Content),
            ("outro", Role::Outro),
        ] {
            let id = m.new_id();
            m.segments.push(Segment {
                role,
                ..Segment::new(id, name, 0.0, 4.0)
            });
        }
        m.transitions = vec![Transition::Crossfade { secs: 0.5 }; 3];
        m
    }

    fn order(m: &Montage) -> String {
        let names = m.segments.iter().map(|s| s.source.to_string_lossy());
        names.collect::<Vec<_>>().join(" ")
    }

    fn add(m: &mut Montage, h: &mut History, names: &[&str], after: Option<u64>) -> usize {
        let parts = names.iter().zip(0..).map(|(n, i)| part(n, f64::from(i)));
        let (ready, _) = measure(parts.collect(), |_| Some(10.0));
        let (command, first) = insert(m, ready, after).unwrap();
        h.apply(m, command, Instant::now()).unwrap();
        first
    }

    #[test]
    fn at_the_end_is_before_the_outro_and_oldest_first() {
        let mut m = montage();
        let parts = vec![part("new", 9.0), part("old", 1.0), part("mid", 5.0)];
        let (ready, unreadable) = measure(parts, |_| Some(10.0));
        assert!(unreadable.is_empty());
        let (command, first) = insert(&mut m, ready, None).unwrap();
        command.apply(&mut m).unwrap();
        assert_eq!(order(&m), "intro a b old mid new outro");
        assert_eq!(first, 3);
        // Whole, with only the events inside it, joined with cuts. The outro keeps its own.
        assert_eq!((m.segments[3].src_in, m.segments[3].src_out), (0.0, 10.0));
        assert_eq!(m.segments[3].events, [1.0]);
        assert!(m.transitions[2..5].iter().all(|t| *t == Transition::Cut));
        assert_eq!(m.transitions[5], Transition::Crossfade { secs: 0.5 });
    }

    #[test]
    fn after_a_clip_leaves_the_others_alone_and_is_one_undo_step() {
        let mut m = montage();
        m.segments[2].speed = 0.5;
        let before = m.clone();
        let mut h = History::default();
        let a = m.segments[1].id;
        assert_eq!(add(&mut m, &mut h, &["x", "y"], Some(a)), 2);
        assert_eq!(order(&m), "intro a x y b outro");
        assert_eq!(m.segments[4], before.segments[2]);
        h.undo(&mut m).unwrap();
        assert_eq!(m.segments, before.segments);
        assert_eq!(m.transitions, before.transitions);
        assert!(!h.can_undo());
        h.redo(&mut m).unwrap();
        assert_eq!(order(&m), "intro a x y b outro");
    }

    #[test]
    fn added_clips_stay_between_the_intro_and_the_outro() {
        for (after, want) in [(0, "intro x a b outro"), (3, "intro a b x outro")] {
            let mut m = montage();
            let id = m.segments[after].id;
            add(&mut m, &mut History::default(), &["x"], Some(id));
            assert_eq!(order(&m), want);
        }
        // The clip it should follow was deleted meanwhile.
        let mut m = montage();
        add(&mut m, &mut History::default(), &["x"], Some(999));
        assert_eq!(order(&m), "intro a b x outro");
        // Nothing in the montage yet.
        let mut m = Montage::new("Empty", Format::of_shape(Shape::Horizontal, 1080, 60));
        add(&mut m, &mut History::default(), &["x", "y"], None);
        assert_eq!(order(&m), "x y");
    }

    #[test]
    fn unreadable_files_are_left_out_and_named() {
        let parts = vec![part("one", 1.0), part("broken", 2.0), part("two", 3.0)];
        let (ready, unreadable) = measure(parts, |p| (p != Path::new("broken")).then_some(10.0));
        assert_eq!(ready.len(), 2);
        assert_eq!(left_out(&unreadable), "Couldn't read “broken”");
        let names: Vec<String> = ["a", "b", "c", "d", "e"].map(String::from).into();
        assert_eq!(left_out(&names[..2]), "Couldn't read “a” and “b”");
        assert_eq!(left_out(&names), "Couldn't read “a”, “b”, “c” and 2 more");
        assert!(insert(&mut montage(), Vec::new(), None).is_none());
    }

    #[test]
    fn a_highlight_keeps_its_part_and_sorts_by_when_it_happened() {
        // A 100 s recording that ended at 1000 s: 20 s in is 920 s, before a clip at 950 s.
        let highlight = Part {
            range: Some((20.0, 28.0)),
            ..part("recording", 1020.0)
        };
        let (ready, _) = measure(vec![part("clip", 950.0), highlight], |_| Some(100.0));
        assert_eq!(ready[0].range, Some((20.0, 28.0)));
        assert_eq!(ready[0].when, 920.0);
        assert_eq!(ready[1].name, "clip");
    }

    #[test]
    fn what_is_in_the_montage_already() {
        let m = montage();
        assert!(uses(&m, Path::new("a"), None));
        assert!(uses(&m, Path::new("a"), Some((3.0, 8.0))));
        assert!(!uses(&m, Path::new("a"), Some((4.0, 8.0))));
        assert!(!uses(&m, Path::new("intro"), None));
        assert!(!uses(&m, Path::new("c"), None));
    }
}

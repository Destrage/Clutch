//! Variable suggestions while a placeholder is typed in a text source's text: which placeholder
//! the cursor is in, the names that fit it, completing it, and placeholders that name nothing.
//!
//! Offsets are UTF-8 byte offsets, as Slint's `TextInput` reports and takes them.

use crate::name_match;
use estream_capture::media::text_vars::{self, Vars};
use estream_project::variables;

/// Most rows the list shows.
const MAX_ROWS: usize = 8;

/// A name a placeholder can use.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub name: String,
    /// "Setup", "Shared", "Built-in" or "Channel".
    pub group: &'static str,
    /// What `{name}` shows now, on one line.
    pub value: String,
}

/// The placeholder the cursor is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Placeholder<'a> {
    /// Where its `{` is.
    pub start: usize,
    /// Where the text a pick replaces ends: the cursor, or past the placeholder's `}` when the
    /// cursor is inside a closed one.
    pub end: usize,
    /// What's typed between `{` and the cursor.
    pub query: &'a str,
    /// Whether it already has its `}`.
    pub closed: bool,
}

fn floor_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The placeholder the cursor at `cursor` is in, read as text sources read them: `{{` and `}}`
/// are literal braces, and a placeholder doesn't run across a line.
pub fn placeholder_at(text: &str, cursor: usize) -> Option<Placeholder<'_>> {
    let cursor = floor_boundary(text, cursor);
    let bytes = text.as_bytes();
    let mut open = None;
    let mut i = 0;
    while i < cursor {
        match (open, bytes[i]) {
            (None, b'{') if bytes.get(i + 1) == Some(&b'{') => i += 2,
            (None, b'}') if bytes.get(i + 1) == Some(&b'}') => i += 2,
            (None, b'{') => {
                open = Some(i);
                i += 1;
            }
            (Some(_), b'}' | b'\n') => {
                open = None;
                i += 1;
            }
            _ => i += 1,
        }
    }
    // `{{` reaching past the cursor was skipped whole: the cursor sits in a literal brace.
    let start = open.filter(|_| i == cursor)?;
    let query = &text[start + 1..cursor];
    let rest = &text[cursor..];
    let close = rest
        .find(['{', '}', '\n'])
        .filter(|&j| rest.as_bytes()[j] == b'}');
    Some(Placeholder {
        start,
        end: close.map_or(cursor, |j| cursor + j + 1),
        query,
        closed: close.is_some(),
    })
}

/// The rows to show with the cursor at `cursor`: none outside a placeholder, when nothing
/// matches, or when the placeholder is already complete.
pub fn suggest<'a>(hints: &'a [Hint], text: &str, cursor: usize) -> Vec<&'a Hint> {
    let Some(p) = placeholder_at(text, cursor) else {
        return Vec::new();
    };
    let query = p.query.trim_start();
    if p.closed && hints.iter().any(|h| h.name == query.trim_end()) {
        return Vec::new();
    }
    name_match::matching(hints.iter().map(|h| h.name.as_str()), query)
        .into_iter()
        .take(MAX_ROWS)
        .filter_map(|name| hints.iter().find(|h| h.name == name))
        .collect()
}

/// `text` with the placeholder at `cursor` completed to `{name}`, and the cursor after it.
pub fn insert(text: &str, cursor: usize, name: &str) -> (String, usize) {
    let cursor = floor_boundary(text, cursor);
    let Some(p) = placeholder_at(text, cursor) else {
        return (text.to_owned(), cursor);
    };
    let filled = format!("{{{name}}}");
    let out = format!("{}{filled}{}", &text[..p.start], &text[p.end..]);
    (out, p.start + filled.len())
}

/// The closed placeholders in `text`, as text sources read them: each as typed (`{ game }`) and
/// the name it asks for (`game`).
pub fn placeholders(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
            continue;
        }
        if let Some(after) = tail.strip_prefix('}') {
            rest = after;
            continue;
        }
        let Some(end) = tail.find('}') else { break };
        out.push((&tail[..=end], tail[1..end].trim()));
        rest = &tail[end + 1..];
    }
    out
}

/// The variable a placeholder's name reads: `countdown:start` reads `start`.
pub fn variable_name(name: &str) -> &str {
    name.strip_prefix("countdown:").map_or(name, str::trim)
}

/// The placeholders in `text` that match no name (`known` says which names exist), each as
/// typed and once.
pub fn unknown(text: &str, known: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (typed, name) in placeholders(text) {
        if !known(name) && !known(variable_name(name)) && !out.iter().any(|u| u == typed) {
            out.push(typed.to_owned());
        }
    }
    out
}

/// Every name a text source's placeholder can use, with what it shows now: the setup's and
/// shared variables, the built-ins, then the channel's.
pub fn hints(vars: &Vars, now_ms: i64) -> Vec<Hint> {
    let shows = |name: &str| one_line(&text_vars::fill_with(&format!("{{{name}}}"), vars, now_ms));
    let own = vars.variables.iter().map(|v| Hint {
        name: v.name.clone(),
        group: if v.shared { "Shared" } else { "Setup" },
        value: shows(&v.name),
    });
    let built_in = variables::BUILT_IN.iter().map(|&name| Hint {
        name: name.into(),
        group: "Built-in",
        value: shows(name),
    });
    let channel = variables::CHANNEL.iter().map(|&name| Hint {
        name: name.into(),
        group: "Channel",
        value: shows(name),
    });
    own.chain(built_in).chain(channel).collect()
}

/// Whether a text source's `{name}` shows a value rather than staying as typed.
pub fn known(hints: &[Hint], name: &str) -> bool {
    hints.iter().any(|h| h.name == name)
}

/// `value` cut to one short line for a list row.
pub fn one_line(value: &str) -> String {
    let line = value.lines().next().unwrap_or_default().trim();
    let more = value.trim().contains('\n');
    let mut out: String = line.chars().take(24).collect();
    if more || line.chars().count() > 24 {
        out.push('…');
    }
    if out.is_empty() { "–".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Hint> {
        [
            ("game", "Setup"),
            ("followers.twitch", "Channel"),
            ("followers.kick", "Channel"),
            ("latest.follower", "Channel"),
            ("next stream", "Setup"),
        ]
        .into_iter()
        .map(|(name, group)| Hint {
            name: name.into(),
            group,
            value: String::new(),
        })
        .collect()
    }

    fn names(rows: Vec<&Hint>) -> Vec<&str> {
        rows.into_iter().map(|h| h.name.as_str()).collect()
    }

    #[test]
    fn placeholder_being_typed() {
        let t = "Followers: {fol";
        let p = placeholder_at(t, t.len()).unwrap();
        assert_eq!(
            (p.start, p.end, p.query, p.closed),
            (11, t.len(), "fol", false)
        );
        assert_eq!(placeholder_at("{", 1).unwrap().query, "");
        assert!(placeholder_at("no braces", 3).is_none());
    }

    #[test]
    fn inside_a_closed_placeholder() {
        let t = "a {folowers} b";
        let p = placeholder_at(t, 6).unwrap();
        assert_eq!((p.query, p.end, p.closed), ("fol", 12, true));
        assert!(placeholder_at(t, t.len()).is_none(), "after the brace");
        assert!(placeholder_at(t, 2).is_none(), "before the brace");
    }

    #[test]
    fn literal_braces_and_lines() {
        assert!(placeholder_at("{{", 2).is_none());
        assert!(placeholder_at("{{", 1).is_none(), "between the two braces");
        assert!(placeholder_at("{{x", 3).is_none());
        assert_eq!(placeholder_at("{{ {ga", 6).unwrap().query, "ga");
        assert!(placeholder_at("{ab\ncd", 6).is_none());
        // A `{` after the cursor isn't this placeholder's end.
        let p = placeholder_at("{ga {x}", 3).unwrap();
        assert_eq!((p.end, p.closed), (3, false));
    }

    #[test]
    fn multi_byte_text() {
        let t = "Café · {lat";
        let p = placeholder_at(t, t.len()).unwrap();
        assert_eq!(p.query, "lat");
        // A cursor inside a character counts from the character's start.
        assert!(placeholder_at("é{", 1).is_none());
        assert_eq!(
            insert(t, t.len(), "latest.follower").0,
            "Café · {latest.follower}"
        );
    }

    #[test]
    fn suggestions_narrow_and_hide() {
        let h = sample();
        assert_eq!(
            names(suggest(&h, "{fol", 4))[..2],
            ["followers.twitch", "followers.kick"]
        );
        assert_eq!(
            names(suggest(&h, "{next s", 7)),
            ["next stream"],
            "names with spaces"
        );
        assert_eq!(suggest(&h, "{", 1).len(), 5);
        assert!(suggest(&h, "{zzz", 4).is_empty());
        assert!(suggest(&h, "{game}", 5).is_empty(), "already complete");
        assert_eq!(
            names(suggest(&h, "{gam}", 4)),
            ["game"],
            "closed but misspelled"
        );
        assert!(suggest(&h, "plain", 3).is_empty());
    }

    #[test]
    fn insert_completes_and_moves_the_cursor() {
        let (t, c) = insert("Followers: {fol", 15, "followers.twitch");
        assert_eq!(t, "Followers: {followers.twitch}");
        assert_eq!(c, t.len());
        let (t, c) = insert("a {folowers} b", 6, "followers.kick");
        assert_eq!((t.as_str(), c), ("a {followers.kick} b", 18));
        assert_eq!(insert("plain", 2, "game"), ("plain".into(), 2));
    }

    #[test]
    fn unknown_placeholders() {
        let h = sample();
        let known = |n: &str| h.iter().any(|x| x.name == n) || n == "uptime";
        assert_eq!(
            unknown(
                "{game} {folowers.twitch} {{x}} {uptime} {nope} {nope}",
                known
            ),
            ["{folowers.twitch}", "{nope}"]
        );
        assert_eq!(
            unknown("{countdown:game} { game }", known),
            Vec::<String>::new()
        );
        assert!(unknown("{open", known).is_empty());
    }

    #[test]
    fn hints_cover_every_group() {
        use estream_project::{VarValue, Variable};
        let vars = Vars {
            variables: vec![Variable::new("game", VarValue::Text("Apex".into()))],
            channel: [("followers.twitch".to_owned(), "12".to_owned())].into(),
            ..Default::default()
        };
        let h = hints(&vars, 0);
        let row = |n: &str| h.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (row("game").group, row("game").value.as_str()),
            ("Setup", "Apex")
        );
        assert_eq!(row("uptime").group, "Built-in");
        assert_eq!(row("followers.twitch").value, "12");
        assert_eq!(row("followers.kick").value, "–", "not arrived yet");
        assert!(known(&h, "latest.follower"));
        assert!(!known(&h, "folowers.twitch"));
    }

    #[test]
    fn values_on_one_line() {
        assert_eq!(one_line(""), "–");
        assert_eq!(one_line("1170"), "1170");
        assert_eq!(one_line("a\nb"), "a…");
        assert_eq!(one_line(&"x".repeat(30)), format!("{}…", "x".repeat(24)));
    }
}

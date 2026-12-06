//! Narrowing a list of names to what's typed, for the name pickers.

/// The names that contain `query`, ignoring case and surrounding spaces: exact matches first,
/// then names starting with it, then the rest, each group in list order. Every name when
/// `query` is blank.
pub fn matching<'a>(names: impl IntoIterator<Item = &'a str>, query: &str) -> Vec<&'a str> {
    let q = query.trim().to_lowercase();
    let mut found: Vec<(u8, &str)> = names
        .into_iter()
        .filter_map(|n| {
            let l = n.to_lowercase();
            let rank = if q.is_empty() || l == q {
                0
            } else if l.starts_with(&q) {
                1
            } else if l.contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, n))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, n)| n).collect()
}

#[cfg(test)]
mod tests {
    use super::matching;

    #[test]
    fn exact_then_starting_then_containing() {
        let names = ["endgame", "game_mode", "Game", "accent"];
        assert_eq!(matching(names, " game "), ["Game", "game_mode", "endgame"]);
        assert_eq!(matching(names, ""), names);
        assert!(matching(names, "xyz").is_empty());
    }
}

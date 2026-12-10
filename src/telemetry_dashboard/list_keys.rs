//! Keys for lists whose names come from the station.
//!
//! Two rows with the same key stop the app: a debug build at once, a release
//! build when the list changes, with old rows left on the page. A station's
//! message must never do that, so a repeated name gets a number.
use std::collections::HashSet;

/// Each item with its own key: its name, or the name and a number when an
/// earlier item already has that key.
pub(crate) fn keyed<T>(
    items: impl IntoIterator<Item = T>,
    name: impl Fn(&T) -> String,
) -> Vec<(String, T)> {
    let mut used = HashSet::new();
    items
        .into_iter()
        .map(|item| {
            let name = name(&item);
            let mut key = name.clone();
            let mut count = 1;
            while !used.insert(key.clone()) {
                count += 1;
                key = format!("{name}#{count}");
            }
            (key, item)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::keyed;

    fn keys(names: &[&str]) -> Vec<String> {
        keyed(names, |name| name.to_string())
            .into_iter()
            .map(|(key, _)| key)
            .collect()
    }

    #[test]
    fn different_names_stay_as_they_are() {
        assert_eq!(keys(&["AB", "VB", ""]), ["AB", "VB", ""]);
    }

    /// A key follows its row, not its place: focus, typed text and a press in
    /// progress stay with the row when others come, go or move.
    #[test]
    fn a_key_stays_with_its_row() {
        let all = keys(&["RF", "AB", "VB"]);
        assert_eq!(keys(&["AB", "VB"]), all[1..]);
        assert_eq!(keys(&["VB", "AB"]), [all[2].clone(), all[1].clone()]);
    }

    #[test]
    fn repeated_names_never_share_a_key() {
        assert_eq!(
            keys(&["board", "board", "board"]),
            ["board", "board#2", "board#3"]
        );
        assert_eq!(keys(&["", ""]), ["", "#2"]);
        assert_eq!(
            keys(&["a", "a#2", "a", "a#2"]),
            ["a", "a#2", "a#3", "a#2#2"]
        );
    }
}

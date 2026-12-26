//! Finding words in a text, whatever their case, and wherever its lines are
//! broken: any run of spaces and new lines is as good as another.
use std::ops::Range;

/// What's looked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Query(Vec<char>);

impl Query {
    /// None if there's nothing to look for.
    pub fn new(words: &str) -> Option<Self> {
        let words: Vec<_> = words.split_whitespace().collect();
        let folded: Vec<char> = words.join(" ").chars().flat_map(folded).collect();
        (!folded.is_empty()).then_some(Query(folded))
    }
    /// Where it is among `letters`, each with its place: the places of the
    /// first and last letter of each time, none over another.
    pub fn among<T: Copy>(&self, letters: impl Iterator<Item = (T, char)> + Clone) -> Vec<(T, T)> {
        let mut found = vec![];
        let mut rest = letters;
        while let Some((place, letter)) = rest.next() {
            if folded(letter).next() != Some(self.0[0]) {
                continue;
            }
            if let Some((last, after)) = self.goes_on((place, letter), rest.clone()) {
                found.push((place, last));
                rest = after;
            }
        }
        found
    }
    /// Whether it's here, from `first` on: its last letter's place, and what
    /// comes after it.
    fn goes_on<T: Copy, L: Iterator<Item = (T, char)>>(
        &self,
        first: (T, char),
        mut rest: L,
    ) -> Option<(T, L)> {
        let (mut last, mut letter) = first;
        let mut wanted = self.0.iter().copied().peekable();
        let mut spaced = false;
        loop {
            // One space for them all.
            if !(spaced && letter.is_whitespace()) {
                spaced = letter.is_whitespace();
                for one in folded(letter) {
                    if wanted.next()? != one {
                        return None;
                    }
                }
            }
            if wanted.peek().is_none() {
                return Some((last, rest));
            }
            (last, letter) = rest.next()?;
        }
    }
    /// Where it is in a text.
    pub fn within(&self, text: &str) -> Vec<Range<usize>> {
        let letters = text.char_indices().map(|(at, c)| ((at, c.len_utf8()), c));
        let found = self.among(letters).into_iter();
        found
            .map(|((start, _), (last, long))| start..last + long)
            .collect()
    }
}
fn folded(letter: char) -> impl Iterator<Item = char> {
    let letter = if letter.is_whitespace() { ' ' } else { letter };
    letter.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(words: &str, text: &'a str) -> Vec<&'a str> {
        let query = Query::new(words).unwrap();
        let found = query.within(text).into_iter();
        found.map(|part| &text[part]).collect()
    }

    #[test]
    fn words_are_found_in_any_case_and_over_the_end_of_a_line() {
        assert_eq!(
            found("the Sea", "The sea, THE\n   SEA; these"),
            ["The sea", "THE\n   SEA"]
        );
        assert_eq!(found("été", "Un ÉTÉ, un été"), ["ÉTÉ", "été"]);
        assert_eq!(found("  a  b ", "a b"), ["a b"]);
        assert!(found("sea", "se").is_empty());
        assert!(found("ab", "").is_empty());
    }
    #[test]
    fn none_is_over_another_and_a_false_start_loses_nothing() {
        assert_eq!(found("aa", "aaaaa").len(), 2);
        assert_eq!(found("aab", "aaab"), ["aab"]);
    }
    #[test]
    fn nothing_to_look_for_is_no_query() {
        assert_eq!(Query::new(" \n"), None);
    }
}

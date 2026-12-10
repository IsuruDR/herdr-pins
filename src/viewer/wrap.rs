//! Pure text layout that measures text in terminal columns, not characters.
//! A wide character such as "日" or "✅" takes two columns.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Columns that `text` takes in a terminal (unicode-width).
pub fn display_width(text: &str) -> usize {
    text.width()
}

/// `text` with spaces added at the end until it is `width` columns wide.
/// Text that is already as wide or wider comes back unchanged.
pub fn pad_to_width(text: &str, width: usize) -> String {
    let missing_columns = width.saturating_sub(display_width(text));
    format!("{text}{}", " ".repeat(missing_columns))
}

/// Rows of at most `width` columns.
pub fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    if display_width(text) <= width {
        return vec![text.to_string()];
    }
    let mut rows = Vec::new();
    let mut open_row = String::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let fits_after_a_space = display_width(&open_row) + 1 + display_width(word) <= width;
        if !open_row.is_empty() && fits_after_a_space {
            open_row.push(' ');
        } else if !open_row.is_empty() {
            rows.push(std::mem::take(&mut open_row));
        }
        for character in word.chars() {
            let character_width = character.width().unwrap_or(0);
            if !open_row.is_empty() && display_width(&open_row) + character_width > width {
                rows.push(std::mem::take(&mut open_row));
            }
            open_row.push(character);
        }
    }
    rows.push(open_row);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_words_breaks_at_the_last_space_that_fits() {
        assert_eq!(
            wrap_words("the setup is complete", 10),
            ["the setup", "is", "complete"]
        );
        assert_eq!(wrap_words("a  b", 10), ["a  b"]);
        assert_eq!(wrap_words("", 10), [""]);
    }

    #[test]
    fn word_wider_than_the_width_is_cut_and_the_rest_continues() {
        assert_eq!(wrap_words("abcdefghij k", 4), ["abcd", "efgh", "ij k"]);
        assert_eq!(wrap_words("ab abcdefgh", 4), ["ab", "abcd", "efgh"]);
        assert_eq!(wrap_words("ab", 0), ["a", "b"]);
    }

    #[test]
    fn width_is_counted_in_display_columns() {
        assert_eq!(display_width("日本"), 4);
        assert_eq!(wrap_words("日本語", 5), ["日本", "語"]);
        assert_eq!(wrap_words("✅ done", 6), ["✅", "done"]);
        assert_eq!(pad_to_width("日本", 6), "日本  ");
    }
}

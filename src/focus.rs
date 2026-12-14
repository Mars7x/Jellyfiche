//! One paint-only keyboard indicator for the window (the shared widgets'
//! `Ring`), and keyboard navigation between items. Items in a virtual list
//! share logical focus and never need individual Skaera focus handles.

pub fn vertical_item(index: usize, columns: usize, count: usize, down: bool) -> usize {
    let columns = columns.max(1);
    if down {
        index
            .checked_add(columns)
            .filter(|&i| i < count)
            .unwrap_or(index)
    } else {
        index.checked_sub(columns).unwrap_or(index)
    }
}

pub fn navigation_key(key: &str) -> bool {
    matches!(
        key,
        "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "tab"
    )
}

/// The window's focus ring: the shared widgets'.
pub use skaera::widgets::focus::Ring;

#[cfg(test)]
mod navigation_tests {
    #[test]
    fn vertical_edges_preserve_columns_in_complete_and_partial_rows() {
        for columns in 1..8 {
            for count in 1..30 {
                for index in 0..count {
                    for down in [false, true] {
                        let next = super::vertical_item(index, columns, count, down);
                        assert!(next < count);
                        assert_eq!(next % columns, index % columns);
                        if (down && index + columns >= count) || (!down && index < columns) {
                            assert_eq!(next, index);
                        }
                    }
                }
            }
        }
    }
}

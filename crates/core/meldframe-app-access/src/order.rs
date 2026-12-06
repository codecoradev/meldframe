//! Putting rows in order. The screens hold at most 200 rows, so an insertion sort does: it is stable, needs no scratch
//! memory and, unlike the standard library's sort, adds a few hundred bytes to the page for each row type instead of
//! several kilobytes (the web build is held to a size budget, E8.4.4).

/// Put `rows` in order: a row goes after another when `after(a, b)` says `a` comes after `b`.
pub(crate) fn sort_by<T>(rows: &mut [T], after: impl Fn(&T, &T) -> bool) {
    for i in 1..rows.len() {
        let mut j = i;
        while j > 0 && after(&rows[j - 1], &rows[j]) {
            rows.swap(j - 1, j);
            j -= 1;
        }
    }
}

//! Which page of the older document each page of the newer one is (#3738).

use std::hash::{Hash as _, Hasher as _};

use crate::Word;

/// Pages alike by at least this are the same page, changed.
const SAME: f64 = 0.5;
/// A page out of its place is taken for a moved one only when it is this much the same.
const MOVED: f64 = 0.85;
/// The most pairs of pages weighed against each other, after the pages alike at both ends are set aside.
const MAX_PAIRS: usize = 250_000;

/// For each page of the newer document, the page of the older one it is compared with; `None` for one that was
/// added. Pages are known by their words. Pages without a match between two that have one pair up in order when
/// both documents have as many there. Without words on either side (scans), page n is page n.
pub fn counterparts(old: &[Word], new: &[Word], old_pages: usize, new_pages: usize) -> Vec<Option<usize>> {
    let by_number = |p: usize| (p < old_pages).then_some(p);
    if old.is_empty() || new.is_empty() {
        return (0..new_pages).map(by_number).collect();
    }
    let (a, b) = (bags(old, old_pages), bags(new, new_pages));
    let mut pairs: Vec<Option<usize>> = vec![None; new_pages];
    let same = |i: usize, j: usize| a.get(i).zip(b.get(j)).is_some_and(|(x, y)| x == y);
    let head = (0..old_pages.min(new_pages)).take_while(|&p| same(p, p)).count();
    let tail = (0..(old_pages - head).min(new_pages - head)).take_while(|&k| same(old_pages - 1 - k, new_pages - 1 - k)).count();
    for (p, pair) in pairs.iter_mut().enumerate() {
        if p < head {
            *pair = Some(p);
        } else if p >= new_pages - tail {
            *pair = Some(old_pages - (new_pages - p));
        }
    }
    let (rows, columns) = (old_pages - tail - head, new_pages - tail - head);
    if rows.saturating_mul(columns) > MAX_PAIRS {
        // Too many to weigh: the middle goes by number, as far as it goes.
        for (p, pair) in pairs.iter_mut().enumerate().skip(head).take(columns) {
            *pair = (p < old_pages - tail).then_some(p);
        }
        return pairs;
    }
    let alike: Vec<Vec<f64>> = (0..rows).map(|i| (0..columns).map(|j| likeness(&a[head + i], &b[head + j])).collect()).collect();
    for (i, j) in in_order(&alike, rows, columns) {
        pairs[head + j] = Some(head + i);
    }
    fill_gaps(&mut pairs, head, rows, columns);
    // What is left on both sides and nearly the same was moved.
    let mut free: Vec<usize> = (head..head + rows).filter(|i| !pairs.contains(&Some(*i))).collect();
    for (j, pair) in pairs.iter_mut().enumerate().skip(head).take(columns).filter(|(_, p)| p.is_none()) {
        let best = free.iter().enumerate().map(|(k, i)| (k, alike[i - head][j - head])).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, _)) = best.filter(|(_, v)| *v >= MOVED) {
            *pair = Some(free.remove(k));
        }
    }
    pairs
}

/// Each page's words, sorted, as hashes.
fn bags(words: &[Word], pages: usize) -> Vec<Vec<u64>> {
    let mut bags = vec![Vec::new(); pages];
    for w in words {
        if let Some(bag) = bags.get_mut(w.page) {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            w.text.hash(&mut h);
            bag.push(h.finish());
        }
    }
    bags.iter_mut().for_each(|b| b.sort_unstable());
    bags
}

/// The part of both pages' words that they share, 0 to 1. A page without words is like no page.
fn likeness(a: &[u64], b: &[u64]) -> f64 {
    let (mut i, mut j, mut shared) = (0, 0, 0usize);
    while let (Some(x), Some(y)) = (a.get(i), b.get(j)) {
        match x.cmp(y) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (i, j, shared) = (i + 1, j + 1, shared + 1),
        }
    }
    if a.is_empty() || b.is_empty() { 0.0 } else { 2.0 * shared as f64 / (a.len() + b.len()) as f64 }
}

/// The pairs, in order in both documents, that are alike most in all.
fn in_order(alike: &[Vec<f64>], rows: usize, columns: usize) -> Vec<(usize, usize)> {
    let mut best = vec![vec![0.0; columns + 1]; rows + 1];
    for i in (0..rows).rev() {
        for j in (0..columns).rev() {
            let paired = if alike[i][j] >= SAME { alike[i][j] + best[i + 1][j + 1] } else { 0.0 };
            best[i][j] = paired.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < rows && j < columns {
        if alike[i][j] >= SAME && best[i][j] == alike[i][j] + best[i + 1][j + 1] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Between two pairs, as many pages left in one document as in the other are the same pages, rewritten.
fn fill_gaps(pairs: &mut [Option<usize>], head: usize, rows: usize, columns: usize) {
    let (mut old, mut start) = (head, head);
    for end in head..=head + columns {
        let next = if end == head + columns { Some(head + rows) } else { pairs[end] };
        let Some(next) = next else { continue };
        if next - old == end - start {
            for k in 0..end - start {
                pairs[start + k] = Some(old + k);
            }
        }
        (old, start) = (next + 1, end + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document with a page for each of `pages`.
    fn document(pages: &[&str]) -> Vec<Word> {
        let words = pages.iter().enumerate().flat_map(|(page, t)| t.split_whitespace().map(move |w| (page, w)));
        words.map(|(page, w)| Word { text: w.into(), page, rect: [0.0; 4] }).collect()
    }

    fn pairs(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
        counterparts(&document(old), &document(new), old.len(), new.len())
    }

    const A: &str = "apples grow in the orchard by spring";
    const B: &str = "boats go down slow rivers at night";
    const C: &str = "castles stand upon hills nobody owns";
    const X: &str = "something wholly new was written here";

    #[test]
    fn pages_keep_their_counterparts_past_added_removed_and_moved_ones() {
        assert_eq!(pairs(&[A, B, C], &[A, X, B, C]), [Some(0), None, Some(1), Some(2)]);
        assert_eq!(pairs(&[A, X, B, C], &[A, B, C]), [Some(0), Some(2), Some(3)]);
        assert_eq!(pairs(&[A, B, C], &[C, A, B]), [Some(2), Some(0), Some(1)], "moved to the front");
        assert_eq!(pairs(&[A, B, C], &[A, "boats go up slow rivers at noon", C]), [Some(0), Some(1), Some(2)], "changed");
        assert_eq!(pairs(&[A, B, C], &[A, X, C]), [Some(0), Some(1), Some(2)], "rewritten in place");
        assert_eq!(pairs(&[A], &[]), []);
    }

    #[test]
    fn pages_without_words_go_by_number() {
        assert_eq!(pairs(&["", ""], &["", "", ""]), [Some(0), Some(1), None]);
        assert_eq!(pairs(&[A, "", B], &[A, "", B]), [Some(0), Some(1), Some(2)], "a picture page between two others");
        assert_eq!(pairs(&[A, B], &["", "", ""]), [Some(0), Some(1), None]);
    }
}

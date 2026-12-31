//! Character alignment (Levenshtein with backtrace), the core of ROVER-style voting.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `a[i] == b[j]`
    Match(usize, usize),
    /// `a[i]` replaced by `b[j]`
    Sub(usize, usize),
    /// `a[i]` has no counterpart in `b`
    Del(usize),
    /// `b[j]` has no counterpart in `a`
    Ins(usize),
}

/// Align `a` to `b`. Ties prefer diagonal moves, then deletions, then insertions,
/// so the result is deterministic.
pub fn align(a: &[char], b: &[char]) -> Vec<Op> {
    let (n, m) = (a.len(), b.len());
    let w = m + 1;
    let mut d = vec![0u32; (n + 1) * w];
    for i in 0..=n {
        d[i * w] = i as u32;
    }
    for j in 0..=m {
        d[j] = j as u32;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            d[i * w + j] = (d[(i - 1) * w + j - 1] + cost)
                .min(d[(i - 1) * w + j] + 1)
                .min(d[i * w + j - 1] + 1);
        }
    }
    let (mut i, mut j) = (n, m);
    let mut ops = Vec::with_capacity(n.max(m));
    while i > 0 || j > 0 {
        if i > 0 && j > 0 {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            if d[i * w + j] == d[(i - 1) * w + j - 1] + cost {
                ops.push(if cost == 0 {
                    Op::Match(i - 1, j - 1)
                } else {
                    Op::Sub(i - 1, j - 1)
                });
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && d[i * w + j] == d[(i - 1) * w + j] + 1 {
            ops.push(Op::Del(i - 1));
            i -= 1;
        } else {
            ops.push(Op::Ins(j - 1));
            j -= 1;
        }
    }
    ops.reverse();
    ops
}

/// An alignment projected onto the pivot (`a`): for every pivot position the
/// matching index in `b` (or `None` if `b` lacks it), and for every gap
/// (`0..=a.len()`) the indices of `b` characters inserted there.
pub struct Projection {
    pub slots: Vec<Option<usize>>,
    pub gaps: Vec<Vec<usize>>,
}

pub fn project(a_len: usize, ops: &[Op]) -> Projection {
    let mut slots = vec![None; a_len];
    let mut gaps = vec![Vec::new(); a_len + 1];
    let mut consumed = 0usize;
    for op in ops {
        match *op {
            Op::Match(i, j) | Op::Sub(i, j) => {
                slots[i] = Some(j);
                consumed = i + 1;
            }
            Op::Del(i) => {
                consumed = i + 1;
            }
            Op::Ins(j) => gaps[consumed].push(j),
        }
    }
    Projection { slots, gaps }
}

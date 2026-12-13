//! Knuth–Plass paragraph breaking with TeX's defaults (FR-007a, FR-007b).

/// Penalty at or above this never breaks; at or below `-INFINITY` always breaks.
pub const INFINITY: i32 = 10_000;
/// Stretch of `\parfillskip` (infinite in TeX).
pub const FIL: f32 = 1.0e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Box,
    Glue { stretch: f32, shrink: f32 },
    Penalty { penalty: i32, flagged: bool },
}

/// A box, glue or penalty with its natural width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    pub width: f32,
    pub kind: Kind,
}

impl Item {
    #[must_use]
    pub fn boxed(width: f32) -> Self {
        Self { width, kind: Kind::Box }
    }
    #[must_use]
    pub fn glue(width: f32, stretch: f32, shrink: f32) -> Self {
        Self { width, kind: Kind::Glue { stretch, shrink } }
    }
    #[must_use]
    pub fn penalty(width: f32, penalty: i32, flagged: bool) -> Self {
        Self { width, kind: Kind::Penalty { penalty, flagged } }
    }
}

/// TeX parameters (plain TeX / LaTeX defaults).
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub tolerance: f32,
    pub line_penalty: f32,
    pub adj_demerits: f32,
    pub double_hyphen_demerits: f32,
    pub final_hyphen_demerits: f32,
    /// FR-007b: at most this many hyphenated lines in a row.
    pub max_hyphen_run: u32,
}

pub const PRETOLERANCE: f32 = 100.0;
pub const TOLERANCE: f32 = 200.0;

impl Default for Params {
    fn default() -> Self {
        Self {
            tolerance: TOLERANCE,
            line_penalty: 10.0,
            adj_demerits: 10_000.0,
            double_hyphen_demerits: 10_000.0,
            final_hyphen_demerits: 5_000.0,
            max_hyphen_run: 2,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Node {
    position: usize,
    fitness: u8,
    width: f32,
    stretch: f32,
    shrink: f32,
    demerits: f32,
    hyphen_run: u32,
    flagged: bool,
    prev: Option<usize>,
}

/// TeX's badness: about 100·r³, capped at 10000.
#[must_use]
pub fn badness(ratio: f32) -> f32 {
    (100.0 * ratio.abs().powi(3)).min(10_000.0)
}

/// Adjustment ratio of a line with natural width `natural`, given its
/// stretch and shrink, set to `width`.
#[must_use]
pub fn ratio(natural: f32, stretch: f32, shrink: f32, width: f32) -> f32 {
    if natural < width {
        if stretch > 0.0 { (width - natural) / stretch } else { f32::INFINITY }
    } else if natural > width {
        if shrink > 0.0 { (width - natural) / shrink } else { f32::NEG_INFINITY }
    } else {
        0.0
    }
}

fn fitness(ratio: f32, bad: f32) -> u8 {
    if ratio < 0.0 {
        u8::from(bad <= 12.0)
    } else if bad > 99.0 {
        3
    } else if bad > 12.0 {
        2
    } else {
        1
    }
}

fn prefix_sums(items: &[Item]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = items.len();
    let (mut sw, mut sy, mut sz) = (vec![0.0f32; n + 1], vec![0.0f32; n + 1], vec![0.0f32; n + 1]);
    for (i, it) in items.iter().enumerate() {
        let (more, less) = match it.kind {
            Kind::Glue { stretch, shrink } => (stretch, shrink),
            _ => (0.0, 0.0),
        };
        let width = if matches!(it.kind, Kind::Penalty { .. }) { 0.0 } else { it.width };
        sw[i + 1] = sw[i] + width;
        sy[i + 1] = sy[i] + more;
        sz[i + 1] = sz[i] + less;
    }
    (sw, sy, sz)
}

/// TeX's demerits for a line ending at a break with `penalty`.
fn demerits(params: &Params, bad: f32, penalty: i32, flagged: bool, forced: bool, from: &Node, fit: u8) -> f32 {
    let p = f32::from(i16::try_from(penalty.clamp(-INFINITY, INFINITY)).unwrap_or(0));
    let mut d = (params.line_penalty + bad).powi(2);
    if p >= 0.0 {
        d += p * p;
    } else if penalty > -INFINITY {
        d -= p * p;
    }
    if flagged && from.flagged {
        d += params.double_hyphen_demerits;
    }
    if forced && from.flagged {
        d += params.final_hyphen_demerits;
    }
    if fit.abs_diff(from.fitness) > 1 {
        d += params.adj_demerits;
    }
    d
}

/// The index after a break at `b`, skipping the discardable glue and
/// penalties that follow it (they vanish at a line start).
fn after_break(items: &[Item], b: usize) -> usize {
    if matches!(items[b].kind, Kind::Box) {
        return b;
    }
    let mut after = b + 1;
    while after < items.len() && !matches!(items[after].kind, Kind::Box) {
        if let Kind::Penalty { penalty, .. } = items[after].kind
            && penalty <= -INFINITY
        {
            break;
        }
        after += 1;
    }
    after
}

/// Optimal break positions (indices into `items`) for lines of `width`, or
/// `None` if no set of breaks keeps every line within tolerance. Hyphenation
/// penalties are skipped when `hyphenate` is false. The paragraph must end in
/// a forced break.
#[must_use]
pub fn knuth_plass(items: &[Item], width: f32, params: &Params, hyphenate: bool) -> Option<Vec<usize>> {
    let n = items.len();
    let (sw, sy, sz) = prefix_sums(items);
    let mut nodes = vec![Node {
        position: 0,
        fitness: 1,
        width: 0.0,
        stretch: 0.0,
        shrink: 0.0,
        demerits: 0.0,
        hyphen_run: 0,
        flagged: false,
        prev: None,
    }];
    let mut active: Vec<usize> = vec![0];

    for b in 0..n {
        let item = items[b];
        let (penalty, flagged, legal) = match item.kind {
            Kind::Box => continue,
            Kind::Glue { .. } => (0, false, b > 0 && matches!(items[b - 1].kind, Kind::Box)),
            Kind::Penalty { penalty, flagged } => {
                let skip = flagged && item.width > 0.0 && !hyphenate;
                (penalty, flagged, penalty < INFINITY && !skip)
            }
        };
        if !legal {
            continue;
        }
        let forced = penalty <= -INFINITY;
        // Best candidate per fitness class: (demerits, from node, ratio).
        let mut best: [Option<(f32, usize)>; 4] = [None; 4];
        let mut keep = Vec::with_capacity(active.len());
        for &a in &active {
            let node = nodes[a];
            let mut natural = sw[b] - node.width;
            if matches!(item.kind, Kind::Penalty { .. }) {
                natural += item.width;
            }
            let r = ratio(natural, sy[b] - node.stretch, sz[b] - node.shrink, width);
            if r < -1.0 || forced {
                // Deactivate; but a forced break may still end a line here.
                if r < -1.0 {
                    continue;
                }
            } else {
                keep.push(a);
            }
            let bad = badness(r);
            if bad > params.tolerance {
                continue;
            }
            if flagged && node.flagged && node.hyphen_run >= params.max_hyphen_run {
                continue;
            }
            let fit = fitness(r, bad);
            let total = node.demerits + demerits(params, bad, penalty, flagged, forced, &node, fit);
            let slot = &mut best[usize::from(fit)];
            if slot.is_none_or(|(t, _)| total < t) {
                *slot = Some((total, a));
            }
        }
        active = keep;
        let after = after_break(items, b);
        for (fit, cand) in best.iter().enumerate() {
            let Some((total, from)) = *cand else { continue };
            let run = if flagged { nodes[from].hyphen_run + 1 } else { 0 };
            nodes.push(Node {
                position: b,
                fitness: u8::try_from(fit).unwrap_or(1),
                width: sw[after],
                stretch: sy[after],
                shrink: sz[after],
                demerits: total,
                hyphen_run: run,
                flagged,
                prev: Some(from),
            });
            active.push(nodes.len() - 1);
        }
        if active.is_empty() {
            return None;
        }
    }
    let last = active
        .iter()
        .copied()
        .filter(|&a| nodes[a].position + 1 == n)
        .min_by(|&x, &y| nodes[x].demerits.total_cmp(&nodes[y].demerits))?;
    let mut breaks = Vec::new();
    let mut cur = Some(last);
    while let Some(i) = cur {
        if nodes[i].prev.is_some() {
            breaks.push(nodes[i].position);
        }
        cur = nodes[i].prev;
    }
    breaks.reverse();
    Some(breaks)
}

/// First-fit breaks: the emergency fallback, and the breaker for ragged text.
/// A box wider than the line ends up on a line of its own.
#[must_use]
pub fn first_fit(items: &[Item], width: f32) -> Vec<usize> {
    let mut breaks = Vec::new();
    let mut line_width = 0.0;
    let mut last_legal: Option<(usize, f32)> = None;
    let mut i = 0;
    let mut line_start = 0;
    while i < items.len() {
        let it = items[i];
        match it.kind {
            Kind::Penalty { penalty, flagged } if penalty <= -INFINITY => {
                let _ = flagged;
                breaks.push(i);
                break;
            }
            Kind::Glue { .. } if i > line_start && matches!(items[i - 1].kind, Kind::Box) => {
                last_legal = Some((i, line_width));
                line_width += it.width;
            }
            Kind::Glue { .. } => line_width += it.width,
            Kind::Penalty { .. } => {}
            Kind::Box => {
                if line_width + it.width > width
                    && let Some((b, _)) = last_legal.take()
                {
                    breaks.push(b);
                    line_start = b + 1;
                    i = line_start;
                    while i < items.len() && matches!(items[i].kind, Kind::Glue { .. }) {
                        i += 1;
                    }
                    line_start = i;
                    line_width = 0.0;
                    continue;
                }
                line_width += it.width;
            }
        }
        i += 1;
    }
    breaks
}

/// Breaks a paragraph as TeX does: a first pass without hyphenation at the
/// pretolerance, a second with hyphenation at the tolerance, then first-fit.
#[must_use]
pub fn break_paragraph(items: &[Item], width: f32) -> Vec<usize> {
    let first = Params { tolerance: PRETOLERANCE, ..Params::default() };
    knuth_plass(items, width, &first, false)
        .or_else(|| knuth_plass(items, width, &Params::default(), true))
        .unwrap_or_else(|| first_fit(items, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words of the given widths separated by TeX-like glue, ended by parfillskip.
    fn para(words: &[f32]) -> Vec<Item> {
        let mut v = Vec::new();
        for (i, w) in words.iter().enumerate() {
            if i > 0 {
                v.push(Item::glue(3.33, 1.67, 1.11));
            }
            v.push(Item::boxed(*w));
        }
        v.push(Item::penalty(0.0, INFINITY, false));
        v.push(Item::glue(0.0, FIL, 0.0));
        v.push(Item::penalty(0.0, -INFINITY, false));
        v
    }

    #[test]
    fn badness_matches_tex() {
        assert!((badness(1.0) - 100.0).abs() < 1e-3);
        assert!((badness(-0.5) - 12.5).abs() < 1e-3);
        assert!((badness(10.0) - 10_000.0).abs() < 1e-3);
        assert!(ratio(10.0, 0.0, 0.0, 12.0).is_infinite() && ratio(10.0, 0.0, 0.0, 12.0) > 0.0);
        assert!(ratio(14.0, 1.0, 0.0, 12.0).is_infinite() && ratio(14.0, 1.0, 0.0, 12.0) < 0.0);
        assert!(ratio(12.0, 1.0, 1.0, 12.0).abs() < f32::EPSILON);
    }

    #[test]
    fn single_short_line_breaks_only_at_end() {
        let items = para(&[20.0, 20.0]);
        assert_eq!(break_paragraph(&items, 100.0), vec![items.len() - 1]);
    }

    #[test]
    fn breaks_into_lines_within_tolerance() {
        let words = vec![20.0; 12];
        let items = para(&words);
        let breaks = break_paragraph(&items, 100.0);
        // Each line holds 4 words: 4·20 + 3·3.33 = 89.99, stretched by 10.
        assert_eq!(breaks.len(), 3);
        for b in &breaks[..2] {
            assert!(matches!(items[*b].kind, Kind::Glue { .. }));
        }
    }

    /// Total demerits of `breaks` (no hyphens, no fitness adjacency), or
    /// `None` if a line is infeasible.
    fn demerits(items: &[Item], breaks: &[usize], width: f32, tol: f32) -> Option<f32> {
        let mut total = 0.0;
        let mut start = 0;
        for &b in breaks {
            let (mut w, mut y, mut z) = (0.0, 0.0, 0.0);
            for it in &items[start..b] {
                match it.kind {
                    Kind::Box => w += it.width,
                    Kind::Glue { stretch, shrink } => { w += it.width; y += stretch; z += shrink; }
                    Kind::Penalty { .. } => {}
                }
            }
            let r = ratio(w, y, z, width);
            if r < -1.0 || badness(r) > tol { return None; }
            total += (10.0 + badness(r)).powi(2);
            start = b + 1;
        }
        Some(total)
    }

    #[test]
    fn knuth_plass_is_optimal_against_brute_force() {
        let params = Params { tolerance: 10_000.0, adj_demerits: 0.0, ..Params::default() };
        for words in [
            vec![30.0, 30.0, 30.0, 12.0, 30.0, 30.0, 25.0],
            vec![40.0, 10.0, 40.0, 10.0, 40.0, 10.0, 40.0],
            vec![20.0, 35.0, 20.0, 35.0, 20.0, 35.0, 20.0, 35.0],
        ] {
            let items = para(&words);
            let glues: Vec<usize> = (0..items.len())
                .filter(|&i| i > 0 && matches!(items[i].kind, Kind::Glue { stretch, .. } if stretch < FIL))
                .collect();
            let end = items.len() - 1;
            let mut best = f32::INFINITY;
            for mask in 0u32..(1 << glues.len()) {
                let mut breaks: Vec<usize> = glues.iter().enumerate().filter(|(k, _)| mask & (1 << k) != 0).map(|(_, g)| *g).collect();
                breaks.push(end);
                if let Some(d) = demerits(&items, &breaks, 100.0, 10_000.0) {
                    best = best.min(d);
                }
            }
            let kp = knuth_plass(&items, 100.0, &params, true).unwrap();
            let got = demerits(&items, &kp, 100.0, 10_000.0).unwrap();
            assert!((got - best).abs() < 1e-2, "{words:?}: kp {got} vs best {best}");
        }
    }

    #[test]
    fn hyphenation_only_on_second_pass() {
        // A long word with one hyphenation point that is needed to fit.
        let mut items = vec![Item::boxed(60.0), Item::glue(3.33, 1.67, 1.11), Item::boxed(25.0)];
        items.push(Item::penalty(3.0, 50, true));
        items.push(Item::boxed(25.0));
        items.extend(para(&[60.0]));
        assert!(knuth_plass(&items, 92.0, &Params { tolerance: PRETOLERANCE, ..Params::default() }, false).is_none());
        let b = knuth_plass(&items, 92.0, &Params::default(), true).unwrap();
        assert!(b.contains(&3), "{b:?}");
    }

    #[test]
    fn at_most_two_hyphenated_lines_in_a_row() {
        let params = Params { tolerance: 10_000.0, ..Params::default() };
        let mut items = Vec::new();
        for _ in 0..4 {
            items.push(Item::boxed(45.0));
            items.push(Item::penalty(3.0, 50, true));
            items.push(Item::boxed(45.0));
            items.push(Item::glue(3.33, 1.67, 1.11));
        }
        items.pop();
        items.extend([Item::penalty(0.0, INFINITY, false), Item::glue(0.0, FIL, 0.0), Item::penalty(0.0, -INFINITY, false)]);
        if let Some(b) = knuth_plass(&items, 50.0, &params, true) {
            let flags: Vec<bool> = b.iter().map(|&i| matches!(items[i].kind, Kind::Penalty { flagged: true, .. })).collect();
            assert!(!flags.windows(3).any(|w| w.iter().all(|f| *f)), "{flags:?}");
        }
    }

    #[test]
    fn overfull_word_gets_its_own_line_in_first_fit() {
        let items = para(&[20.0, 150.0, 20.0]);
        let b = first_fit(&items, 100.0);
        assert_eq!(b.len(), 3);
        assert_eq!(break_paragraph(&items, 100.0).len(), 3);
    }
}

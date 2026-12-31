use crate::Candidate;
use charted_doc::Polygon;

/// Lines overlap when their polygons' IoU is strictly above this.
pub const DEFAULT_GROUP_IOU: f32 = 0.5;

#[derive(Debug, Clone)]
pub struct LineHypothesis {
    pub polygon: Polygon,
    pub candidate: Candidate,
}

/// Group hypotheses (from several engines) that describe the same line.
/// Returns groups of indices into `hyps`, in order of first appearance.
/// A hypothesis joins the group whose first member it overlaps most (IoU above
/// `threshold`); a group never holds two lines from the same engine, because one
/// engine's own lines do not overlap each other.
pub fn group_by_overlap(hyps: &[LineHypothesis], threshold: f32) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (idx, h) in hyps.iter().enumerate() {
        let mut best: Option<(usize, f32)> = None;
        for (gi, g) in groups.iter().enumerate() {
            if g.iter()
                .any(|&m| hyps[m].candidate.engine == h.candidate.engine)
            {
                continue;
            }
            let iou = hyps[g[0]].polygon.iou(&h.polygon);
            if iou > threshold && best.map_or(true, |(_, b)| iou > b) {
                best = Some((gi, iou));
            }
        }
        match best {
            Some((gi, _)) => groups[gi].push(idx),
            None => groups.push(vec![idx]),
        }
    }
    groups
}

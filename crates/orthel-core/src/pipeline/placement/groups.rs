//! Multi-level compound group hierarchy utilities and bottom-up bounding-box aggregation.

use alloc::vec::Vec;

use crate::geom::Rect;
use crate::model::{Graph, Group, GroupBounds, NodePlacement};

/// Look up the direct parent group of `gid` from `groups` without allocating a map.
#[inline]
pub(crate) fn parent_of(groups: &[Group], gid: u32) -> Option<u32> {
    for g in groups {
        if g.id == gid {
            return g.parent_group;
        }
    }
    None
}

/// Depth of `gid` in `groups` (`1` for top-level, `2` for child of top-level, etc.).
pub(crate) fn group_depth(groups: &[Group], mut gid: u32) -> usize {
    let mut d = 1;
    let limit = groups.len();
    while let Some(p) = parent_of(groups, gid) {
        gid = p;
        d += 1;
        if d > limit + 1 {
            break;
        }
    }
    d
}

/// Return the root ancestor group identifier for `gid` (or `gid` itself if top-level).
pub(crate) fn root_group(groups: &[Group], mut gid: u32) -> u32 {
    let mut steps = 0;
    while let Some(p) = parent_of(groups, gid) {
        gid = p;
        steps += 1;
        if steps > groups.len() {
            break;
        }
    }
    gid
}

/// Return the ancestor at `depth` (`0` = root, `group_depth - 1` = `gid`), or `None` if shallower.
pub(crate) fn ancestor_at_depth(groups: &[Group], gid: u32, target_depth: usize) -> Option<u32> {
    let d = group_depth(groups, gid);
    if target_depth >= d {
        return None;
    }
    let mut up = d - 1 - target_depth;
    let mut cur = gid;
    while up > 0 {
        cur = parent_of(groups, cur)?;
        up -= 1;
    }
    Some(cur)
}

/// Returns `true` if `gid` equals `ancestor` or descends from `ancestor`.
pub(crate) fn is_in_group(groups: &[Group], mut gid: u32, ancestor: u32) -> bool {
    let mut steps = 0;
    loop {
        if gid == ancestor {
            return true;
        }
        let Some(p) = parent_of(groups, gid) else {
            return false;
        };
        gid = p;
        steps += 1;
        if steps > groups.len() {
            return false;
        }
    }
}

/// Count how many group container walls separate two adjacent nodes `ga` and `gb`.
pub(crate) fn group_boundary_count(groups: &[Group], ga: Option<u32>, gb: Option<u32>) -> usize {
    if groups.is_empty() {
        return match (ga, gb) {
            (Some(x), Some(y)) if x != y => 2,
            (Some(_), None) | (None, Some(_)) => 1,
            _ => 0,
        };
    }

    match (ga, gb) {
        (None, None) => 0,
        (Some(a), None) => group_depth(groups, a),
        (None, Some(b)) => group_depth(groups, b),
        (Some(a), Some(b)) if a == b => 0,
        (Some(a), Some(b)) => {
            let da = group_depth(groups, a);
            let db = group_depth(groups, b);
            let max_lca = da.min(db);
            let mut lca = 0;
            while lca < max_lca
                && ancestor_at_depth(groups, a, lca) == ancestor_at_depth(groups, b, lca)
            {
                lca += 1;
            }
            (da - lca) + (db - lca)
        }
    }
}

/// Compute deterministic bottom-up padded bounding boxes for all non-empty groups
/// (including ancestor containers that enclose nested child groups).
pub(crate) fn compute_group_bounds(
    graph: &Graph,
    placed_nodes: &[NodePlacement],
    group_padding: f32,
) -> Vec<GroupBounds> {
    let mut raw_ids: Vec<u32> = Vec::new();
    let mut raw_rects: Vec<Rect> = Vec::new();

    for (idx, node) in graph.nodes.iter().enumerate() {
        if let Some(gid) = node.group_id {
            let np = &placed_nodes[idx];
            let node_rect = Rect::from_xywh(np.x, np.y, np.width, np.height);
            if let Some(pos) = raw_ids.iter().position(|&id| id == gid) {
                raw_rects[pos].expand(node_rect);
            } else {
                raw_ids.push(gid);
                raw_rects.push(node_rect);
            }
        }
    }

    if raw_ids.is_empty() {
        return Vec::new();
    }

    // Collect every active group plus all ancestors, paired with nesting depth (`(gid, depth)`).
    let mut active: Vec<(u32, u32)> = Vec::new();
    for &gid in &raw_ids {
        let mut cur = gid;
        let mut steps = 0;
        loop {
            if !active.iter().any(|&(id, _)| id == cur) {
                active.push((cur, group_depth(&graph.groups, cur) as u32));
            }
            let Some(p) = parent_of(&graph.groups, cur) else {
                break;
            };
            cur = p;
            steps += 1;
            if steps > graph.groups.len() {
                break;
            }
        }
    }

    // Insertion-sort descending by depth (deepest first), then ascending by group_id.
    for i in 1..active.len() {
        let mut j = i;
        while j > 0
            && (active[j].1 > active[j - 1].1
                || (active[j].1 == active[j - 1].1 && active[j].0 < active[j - 1].0))
        {
            active.swap(j, j - 1);
            j -= 1;
        }
    }

    let mut final_bounds: Vec<GroupBounds> = Vec::with_capacity(active.len());
    for &(gid, _) in &active {
        let Some(pos) = raw_ids.iter().position(|&id| id == gid) else {
            continue;
        };
        let rect = raw_rects[pos];
        let (x, y, width, height) = rect.padded(group_padding);
        let padded_rect = Rect::from_xywh(x, y, width, height);
        final_bounds.push(GroupBounds {
            group_id: gid,
            x,
            y,
            width,
            height,
        });

        if let Some(parent) = parent_of(&graph.groups, gid) {
            if let Some(p_pos) = raw_ids.iter().position(|&id| id == parent) {
                raw_rects[p_pos].expand(padded_rect);
            } else {
                raw_ids.push(parent);
                raw_rects.push(padded_rect);
            }
        }
    }

    // Deterministic output order by group_id (insertion sort avoids extra sort_by monomorphization).
    for i in 1..final_bounds.len() {
        let mut j = i;
        while j > 0 && final_bounds[j].group_id < final_bounds[j - 1].group_id {
            final_bounds.swap(j, j - 1);
            j -= 1;
        }
    }
    final_bounds
}

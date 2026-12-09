//! Multi-level compound group hierarchy utilities and bottom-up bounding-box aggregation.

use alloc::vec::Vec;

use crate::geom::Rect;
use crate::model::{Graph, Group, GroupBounds, NodePlacement};

/// Look up the direct parent group of `gid` from `groups` without allocating a map.
#[inline(never)]
pub(crate) fn parent_of(groups: &[Group], gid: u32) -> Option<u32> {
    for g in groups {
        if g.id == gid {
            return g.parent_group;
        }
    }
    None
}

/// Depth of `gid` in `groups` (`1` for top-level, `2` for child of top-level, etc.).
#[inline(never)]
pub(crate) fn group_depth(groups: &[Group], mut gid: u32) -> usize {
    let mut d = 1;
    let lim = groups.len() + 1;
    while d <= lim {
        let Some(p) = parent_of(groups, gid) else {
            break;
        };
        gid = p;
        d += 1;
    }
    d
}

/// Return the root ancestor group identifier for `gid` (or `gid` itself if top-level).
#[inline]
pub(crate) fn root_group(groups: &[Group], gid: u32) -> u32 {
    ancestor_at_depth(groups, gid, 0).unwrap_or(gid)
}

/// Return the ancestor at `depth` (`0` = root, `group_depth - 1` = `gid`), or `None` if shallower.
#[inline(never)]
pub(crate) fn ancestor_at_depth(groups: &[Group], gid: u32, target_depth: usize) -> Option<u32> {
    let d = group_depth(groups, gid);
    if target_depth >= d {
        return None;
    }
    let mut cur = gid;
    for _ in 0..(d - 1 - target_depth) {
        cur = parent_of(groups, cur)?;
    }
    Some(cur)
}

/// Returns `true` if `gid` equals `ancestor` or descends from `ancestor`.
#[inline(never)]
pub(crate) fn is_in_group(groups: &[Group], mut gid: u32, ancestor: u32) -> bool {
    let mut steps = 0;
    while steps <= groups.len() {
        if gid == ancestor {
            return true;
        }
        let Some(p) = parent_of(groups, gid) else {
            return false;
        };
        gid = p;
        steps += 1;
    }
    false
}

/// Count how many group container walls separate two adjacent nodes `ga` and `gb`.
#[inline(never)]
pub(crate) fn group_boundary_count(groups: &[Group], ga: Option<u32>, gb: Option<u32>) -> usize {
    match (ga, gb) {
        (None, None) => 0,
        (Some(a), None) => group_depth(groups, a),
        (None, Some(b)) => group_depth(groups, b),
        (Some(a), Some(b)) if a == b => 0,
        (Some(a), Some(b)) => {
            let da = group_depth(groups, a);
            let db = group_depth(groups, b);
            let mut lca = 0;
            while lca < da.min(db)
                && ancestor_at_depth(groups, a, lca) == ancestor_at_depth(groups, b, lca)
            {
                lca += 1;
            }
            (da - lca) + (db - lca)
        }
    }
}

/// Collect every active group referenced by `graph.nodes` plus all ancestors as
/// `[group_id, parent_id, depth]`, returning `(entries, max_depth)`.
#[inline(never)]
pub(super) fn collect_active_groups(graph: &Graph) -> (Vec<[u32; 3]>, u32) {
    let mut act: Vec<[u32; 3]> = Vec::new();
    let mut max_depth = 0_u32;
    let gdefs = &graph.groups;
    for node in &graph.nodes {
        let Some(mut cur) = node.group_id else {
            continue;
        };
        let mut step = 0;
        while step <= gdefs.len() {
            if !act.iter().any(|e| e[0] == cur) {
                let d = group_depth(gdefs, cur) as u32;
                max_depth = max_depth.max(d);
                act.push([cur, parent_of(gdefs, cur).unwrap_or(u32::MAX), d]);
            }
            let Some(p) = parent_of(gdefs, cur) else {
                break;
            };
            cur = p;
            step += 1;
        }
    }
    (act, max_depth)
}

#[inline(never)]
fn expand_raw(raw: &mut Vec<(u32, Rect)>, gid: u32, rect: Rect) {
    for (id, r) in raw.iter_mut() {
        if *id == gid {
            r.expand(rect);
            return;
        }
    }
    raw.push((gid, rect));
}

/// Compute deterministic bottom-up padded bounding boxes for all non-empty groups
/// (including ancestor containers that enclose nested child groups).
pub(crate) fn compute_group_bounds(
    graph: &Graph,
    placed_nodes: &[NodePlacement],
    group_padding: f32,
    group_padding_top: f32,
) -> Vec<GroupBounds> {
    let top_pad = if group_padding_top > 0.0 {
        group_padding_top
    } else {
        group_padding
    };
    let mut raw: Vec<(u32, Rect)> = Vec::new();

    for (idx, node) in graph.nodes.iter().enumerate() {
        if let Some(gid) = node.group_id {
            let np = &placed_nodes[idx];
            expand_raw(
                &mut raw,
                gid,
                Rect::from_xywh(np.x, np.y, np.width, np.height),
            );
        }
    }
    if raw.is_empty() {
        return Vec::new();
    }

    let (mut act, _) = collect_active_groups(graph);
    for i in 1..act.len() {
        let mut j = i;
        while j > 0
            && (act[j][2] > act[j - 1][2]
                || (act[j][2] == act[j - 1][2] && act[j][0] < act[j - 1][0]))
        {
            act.swap(j, j - 1);
            j -= 1;
        }
    }

    let mut final_bounds: Vec<GroupBounds> = Vec::with_capacity(act.len());
    for &[gid, _, _] in &act {
        let Some(&(_, rect)) = raw.iter().find(|(id, _)| *id == gid) else {
            continue;
        };
        let x = rect.min_x - group_padding;
        let y = rect.min_y - top_pad;
        let width = (rect.max_x - rect.min_x) + group_padding * 2.0;
        let height = (rect.max_y - rect.min_y) + top_pad + group_padding;
        let padded = Rect::from_xywh(x, y, width, height);
        final_bounds.push(GroupBounds {
            group_id: gid,
            x,
            y,
            width,
            height,
        });

        if let Some(parent) = parent_of(&graph.groups, gid) {
            expand_raw(&mut raw, parent, padded);
        }
    }

    sort_group_bounds(&mut final_bounds);
    final_bounds
}

/// Deterministically sort `GroupBounds` ascending by `group_id`.
#[inline(never)]
pub(crate) fn sort_group_bounds(bounds: &mut [GroupBounds]) {
    for i in 1..bounds.len() {
        let mut j = i;
        while j > 0 && bounds[j].group_id < bounds[j - 1].group_id {
            bounds.swap(j, j - 1);
            j -= 1;
        }
    }
}

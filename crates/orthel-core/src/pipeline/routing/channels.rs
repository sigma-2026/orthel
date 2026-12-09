//! Direction-aware Left-Edge orthogonal channel track allocator with
//! bidirectional shared-port bus merging (Hashimoto & Stevens 1971; Sander 2004).
//!
//! Assigns centered tracks strictly inside each layer-to-layer gap while:
//! - Merging co-sourced (fan-out) and co-targeted (fan-in) hops into a single
//!   shared vertical bus trunk — even when a port fans out both upward and downward —
//!   dramatically reducing visual ink density and parallel "fence" lines.
//! - Honoring Vertical Constraint Graph (VCG) ordering for upward (`tgt_s < src_s`)
//!   and downward (`tgt_s > src_s`) hops so non-crossing 1-to-N fan-outs and N-to-1
//!   fan-ins route with **zero** unnecessary orthogonal segment crossings.

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::math::{abs_f32, EPS};
use crate::index::sort::sort_by;

/// A single inter-layer hop requesting a track inside `channel` from source
/// secondary coordinate `src_s` to target secondary coordinate `tgt_s`.
#[derive(Debug, Clone, Copy)]
pub(super) struct ChannelRequest {
    pub(super) hop_id: usize,
    pub(super) channel: usize,
    pub(super) src_s: f32,
    pub(super) tgt_s: f32,
    pub(super) dir: u8, // 0 = flat, 1 = up, 2 = down
}

/// Merged vertical bus unit representing either a single hop or a co-sourced /
/// co-targeted bundle sharing one vertical trunk coordinate.
#[derive(Debug, Clone, Copy)]
struct BusGroup {
    /// Start index into `bus_members` slice.
    mem_start: usize,
    /// Number of hops in `bus_members`.
    mem_len: usize,
    /// Minimum world secondary coordinate spanned by this bus.
    lo: f32,
    /// Maximum world secondary coordinate spanned by this bus.
    hi: f32,
    /// 1 = pure upward, 2 = pure downward, 3 = bidirectional (both up & down from same port).
    dir: u8,
    /// Tie-breaker ID.
    key_id: usize,
}

/// Assigned world primary-axis track coordinate for every inter-layer hop.
pub(super) struct ChannelAssignment {
    track_coords: Vec<f32>,
}

impl ChannelAssignment {
    /// Solve crossing-minimizing directional channel track assignment in-place across `0..channel_count`.
    pub(super) fn solve(
        requests: &mut [ChannelRequest],
        layer_primary_bounds: &[(f32, f32)],
        groups: &[crate::model::GroupBounds],
        horizontal: bool,
        edge_spacing: f32,
    ) -> Self {
        let channel_count = layer_primary_bounds.len().saturating_sub(1);
        let mut track_coords = vec![0.0_f32; requests.len()];

        for req in requests.iter_mut() {
            if req.tgt_s + EPS < req.src_s {
                req.dir = 1;
            } else if req.tgt_s > req.src_s + EPS {
                req.dir = 2;
            } else {
                req.dir = 0;
            }
        }

        sort_by(requests, |a, b| {
            a.channel
                .cmp(&b.channel)
                .then_with(|| a.dir.cmp(&b.dir))
                .then_with(|| a.hop_id.cmp(&b.hop_id))
        });

        let mut buses: Vec<BusGroup> = Vec::new();
        let mut bus_members: Vec<usize> = Vec::new();
        let mut used = Vec::new();
        let mut tracks: Vec<f32> = Vec::new();
        let mut assigned_bus: Vec<(usize, usize)> = Vec::new();

        let mut i = 0;
        while i < requests.len() {
            let ch = requests[i].channel;
            let mut j = i + 1;
            while j < requests.len() && requests[j].channel == ch {
                j += 1;
            }
            if ch < channel_count {
                let (raw_lo, raw_hi, forward) =
                    channel_gap(layer_primary_bounds[ch], layer_primary_bounds[ch + 1]);
                let (gap_lo, gap_hi) = inset_for_group_walls(raw_lo, raw_hi, groups, horizontal);
                let center = (gap_lo + gap_hi) * 0.5;
                let gap_span = (gap_hi - gap_lo).max(0.0);

                let mut cur = i;
                while cur < j && requests[cur].dir == 0 {
                    track_coords[requests[cur].hop_id] = center;
                    cur += 1;
                }

                let non_flat = &requests[cur..j];
                if !non_flat.is_empty() {
                    build_shared_buses(non_flat, &mut used, &mut buses, &mut bus_members);

                    // Partition buses into upward (dir=1), downward (dir=2), and bidirectional (dir=3).
                    // Normalize downward buses by negating coordinates so the same VCG packer handles both.
                    let mut up_buses: Vec<BusGroup> = Vec::new();
                    let mut down_buses: Vec<BusGroup> = Vec::new();
                    let mut bi_buses: Vec<BusGroup> = Vec::new();
                    for &b in &buses {
                        match b.dir {
                            1 => up_buses.push(b),
                            2 => down_buses.push(BusGroup {
                                lo: -b.hi,
                                hi: -b.lo,
                                ..b
                            }),
                            _ => bi_buses.push(b),
                        }
                    }

                    sort_by(&mut up_buses, |a, b| {
                        crate::geom::math::cmp_f32(a.lo, b.lo)
                            .then_with(|| crate::geom::math::cmp_f32(a.hi, b.hi))
                            .then_with(|| a.key_id.cmp(&b.key_id))
                    });
                    sort_by(&mut down_buses, |a, b| {
                        crate::geom::math::cmp_f32(a.lo, b.lo)
                            .then_with(|| crate::geom::math::cmp_f32(a.hi, b.hi))
                            .then_with(|| a.key_id.cmp(&b.key_id))
                    });
                    sort_by(&mut bi_buses, |a, b| {
                        crate::geom::math::cmp_f32(a.lo, b.lo)
                            .then_with(|| crate::geom::math::cmp_f32(a.hi, b.hi))
                            .then_with(|| a.key_id.cmp(&b.key_id))
                    });

                    assigned_bus.clear();
                    let (up_tracks, up_min, up_max) =
                        pack_bus_intervals(&up_buses, &mut tracks, &mut assigned_bus);
                    let split_down = assigned_bus.len();
                    let (down_tracks, neg_down_max, neg_down_min) =
                        pack_bus_intervals(&down_buses, &mut tracks, &mut assigned_bus);
                    let (down_min, down_max) = (-neg_down_min, -neg_down_max);
                    let split_bi = assigned_bus.len();
                    let (bi_tracks, bi_min, bi_max) =
                        pack_bus_intervals(&bi_buses, &mut tracks, &mut assigned_bus);

                    let up_down_overlap = up_tracks > 0
                        && down_tracks > 0
                        && up_max > down_min + EPS
                        && down_max > up_min + EPS;
                    let down_offset = if up_down_overlap { up_tracks } else { 0 };
                    let ud_count = if up_down_overlap {
                        up_tracks + down_tracks
                    } else {
                        up_tracks.max(down_tracks)
                    };

                    let span_min = up_min.min(down_min);
                    let span_max = up_max.max(down_max);
                    let bi_overlap = bi_tracks > 0
                        && ud_count > 0
                        && bi_max > span_min + EPS
                        && span_max > bi_min + EPS;
                    let bi_offset = if bi_overlap { ud_count } else { 0 };
                    let track_count = if bi_overlap {
                        (ud_count + bi_tracks).max(1)
                    } else {
                        ud_count.max(bi_tracks).max(1)
                    };

                    let side_margin =
                        crate::geom::math::clamp_f32(edge_spacing, 10.0, 16.0).min(gap_span * 0.2);
                    let usable_span = (gap_span - side_margin * 2.0).max(0.0);
                    let step = edge_spacing.min(usable_span / ((track_count + 1) as f32));
                    let sign = if forward { 1.0_f32 } else { -1.0_f32 };
                    let half_b =
                        side_margin + ((track_count.saturating_sub(1)) as f32) * step * 0.5;

                    // In wide channels (e.g., long edge labels), bias vertical trunks toward the
                    // narrower fan-out (source) or fan-in (target) side so long horizontal runs
                    // stay unbroken for clean label placement.
                    let mut anchor_center = center;
                    if gap_span > half_b * 2.0 + 48.0 {
                        let (mut s_lo, mut s_hi, mut t_lo, mut t_hi) = (
                            f32::INFINITY,
                            f32::NEG_INFINITY,
                            f32::INFINITY,
                            f32::NEG_INFINITY,
                        );
                        for req in non_flat {
                            s_lo = s_lo.min(req.src_s);
                            s_hi = s_hi.max(req.src_s);
                            t_lo = t_lo.min(req.tgt_s);
                            t_hi = t_hi.max(req.tgt_s);
                        }
                        let diff = (t_hi - t_lo) - (s_hi - s_lo);
                        if abs_f32(diff) > 16.0 {
                            anchor_center = if (diff > 0.0) == forward {
                                gap_lo + half_b
                            } else {
                                gap_hi - half_b
                            };
                        }
                    }

                    for (idx, &(b_idx, t_idx)) in assigned_bus.iter().enumerate() {
                        let (bus, eff) = if idx < split_down {
                            (&up_buses[b_idx], t_idx)
                        } else if idx < split_bi {
                            (&down_buses[b_idx], t_idx + down_offset)
                        } else {
                            (&bi_buses[b_idx], t_idx + bi_offset)
                        };
                        let offset = ((eff as f32) - ((track_count as f32 - 1.0) * 0.5)) * step;
                        let coord = anchor_center + sign * offset;
                        for &hop_id in &bus_members[bus.mem_start..bus.mem_start + bus.mem_len] {
                            track_coords[hop_id] = coord;
                        }
                    }
                }
            }
            i = j;
        }

        Self { track_coords }
    }

    #[inline]
    pub(super) fn coord_for(&self, hop_id: usize) -> f32 {
        self.track_coords[hop_id]
    }
}

/// Group co-sourced (fan-out) and co-targeted (fan-in) hops in a channel into
/// shared vertical buses — including bidirectional fan-outs/fan-ins that branch
/// both upward and downward from the same port.
#[inline(never)]
fn build_shared_buses(
    items: &[ChannelRequest],
    used: &mut Vec<bool>,
    buses: &mut Vec<BusGroup>,
    members: &mut Vec<usize>,
) {
    let n = items.len();
    used.clear();
    used.resize(n, false);
    buses.clear();
    members.clear();

    // Pass 1: merge co-sourced fan-out bundles (2+ hops sharing the exact same `src_s`).
    for i in 0..n {
        if used[i] {
            continue;
        }
        let s0 = items[i].src_s;
        let mut cnt = 1_usize;
        for j in (i + 1)..n {
            if !used[j] && abs_f32(items[j].src_s - s0) < EPS {
                cnt += 1;
            }
        }
        if cnt < 2 {
            continue;
        }
        let start = members.len();
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut has_up = false;
        let mut has_down = false;
        for j in i..n {
            if !used[j] && abs_f32(items[j].src_s - s0) < EPS {
                used[j] = true;
                let r = items[j];
                members.push(r.hop_id);
                lo = lo.min(r.src_s).min(r.tgt_s);
                hi = hi.max(r.src_s).max(r.tgt_s);
                if r.dir == 1 {
                    has_up = true;
                } else {
                    has_down = true;
                }
            }
        }
        let dir = if has_up && has_down {
            3
        } else if has_up {
            1
        } else {
            2
        };
        buses.push(BusGroup {
            mem_start: start,
            mem_len: members.len() - start,
            lo,
            hi,
            dir,
            key_id: items[i].hop_id,
        });
    }

    // Pass 2: merge remaining co-targeted fan-in bundles (2+ hops sharing the same `tgt_s`).
    for i in 0..n {
        if used[i] {
            continue;
        }
        let t0 = items[i].tgt_s;
        let mut cnt = 1_usize;
        for j in (i + 1)..n {
            if !used[j] && abs_f32(items[j].tgt_s - t0) < EPS {
                cnt += 1;
            }
        }
        if cnt < 2 {
            continue;
        }
        let start = members.len();
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut has_up = false;
        let mut has_down = false;
        for j in i..n {
            if !used[j] && abs_f32(items[j].tgt_s - t0) < EPS {
                used[j] = true;
                let r = items[j];
                members.push(r.hop_id);
                lo = lo.min(r.src_s).min(r.tgt_s);
                hi = hi.max(r.src_s).max(r.tgt_s);
                if r.dir == 1 {
                    has_up = true;
                } else {
                    has_down = true;
                }
            }
        }
        let dir = if has_up && has_down {
            3
        } else if has_up {
            1
        } else {
            2
        };
        buses.push(BusGroup {
            mem_start: start,
            mem_len: members.len() - start,
            lo,
            hi,
            dir,
            key_id: items[i].hop_id,
        });
    }

    // Pass 3: remaining singleton hops.
    for i in 0..n {
        if used[i] {
            continue;
        }
        let r = items[i];
        let start = members.len();
        members.push(r.hop_id);
        buses.push(BusGroup {
            mem_start: start,
            mem_len: 1,
            lo: r.src_s.min(r.tgt_s),
            hi: r.src_s.max(r.tgt_s),
            dir: r.dir,
            key_id: r.hop_id,
        });
    }
}

/// Direction-aware VCG Left-Edge interval packer for sorted `BusGroup`s.
/// Returns `(tracks_used, min_lo, max_hi)`.
#[inline(never)]
fn pack_bus_intervals(
    buses: &[BusGroup],
    tracks: &mut Vec<f32>,
    out: &mut Vec<(usize, usize)>,
) -> (usize, f32, f32) {
    tracks.clear();
    let (mut min_lo, mut max_hi) = (f32::INFINITY, f32::NEG_INFINITY);

    for (b_idx, bus) in buses.iter().enumerate() {
        min_lo = min_lo.min(bus.lo);
        max_hi = max_hi.max(bus.hi);

        let mut chosen = 0_usize;
        for (r, &track_hi) in tracks.iter().enumerate().rev() {
            if track_hi + EPS >= bus.lo {
                chosen = r + 1;
                break;
            }
        }
        if chosen == tracks.len() {
            tracks.push(bus.hi);
        } else {
            tracks[chosen] = tracks[chosen].max(bus.hi);
        }
        out.push((b_idx, chosen));
    }

    (tracks.len(), min_lo, max_hi)
}

/// Compute `(gap_lo, gap_hi, forward)` between adjacent layer primary bounds `a` and `b`.
/// `forward` is `true` when layer `a` precedes layer `b` along increasing world coordinates.
fn inset_for_group_walls(
    gap_lo: f32,
    gap_hi: f32,
    groups: &[crate::model::GroupBounds],
    horizontal: bool,
) -> (f32, f32) {
    const WALL_CLEAR: f32 = 7.0;
    if groups.is_empty() || gap_hi - gap_lo < 20.0 {
        return (gap_lo, gap_hi);
    }
    let mid = (gap_lo + gap_hi) * 0.5;
    let mut inner_lo = gap_lo;
    let mut inner_hi = gap_hi;
    for gb in groups {
        let (p0, p1) = if horizontal {
            (gb.x, gb.x + gb.width)
        } else {
            (gb.y, gb.y + gb.height)
        };
        if p1 > gap_lo + 1.0 && p1 <= mid + 1.0 {
            inner_lo = inner_lo.max(p1 + WALL_CLEAR);
        }
        if p0 < gap_hi - 1.0 && p0 >= mid - 1.0 {
            inner_hi = inner_hi.min(p0 - WALL_CLEAR);
        }
    }
    if inner_hi - inner_lo >= 8.0 {
        (inner_lo, inner_hi)
    } else {
        (gap_lo, gap_hi)
    }
}

fn channel_gap(a: (f32, f32), b: (f32, f32)) -> (f32, f32, bool) {
    if a.1 <= b.0 {
        (a.1, b.0, true)
    } else if b.1 <= a.0 {
        (b.1, a.0, false)
    } else {
        let mid = ((a.0 + a.1) * 0.5 + (b.0 + b.1) * 0.5) * 0.5;
        (mid, mid, a.0 <= b.0)
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn left_edge_packs_disjoint_intervals_and_separates_overlapping_ones() {
        let mut reqs = vec![
            ChannelRequest {
                hop_id: 0,
                channel: 0,
                src_s: 0.0,
                tgt_s: 40.0,
                dir: 0,
            },
            ChannelRequest {
                hop_id: 1,
                channel: 0,
                src_s: 10.0,
                tgt_s: 50.0,
                dir: 0,
            },
            ChannelRequest {
                hop_id: 2,
                channel: 0,
                src_s: 60.0,
                tgt_s: 90.0,
                dir: 0,
            },
        ];
        let bounds = vec![(0.0, 100.0), (164.0, 264.0)];
        let assigned = ChannelAssignment::solve(&mut reqs, &bounds, &[], true, 12.0);

        assert!(assigned.coord_for(1) < assigned.coord_for(0));
        assert!((assigned.coord_for(2) - assigned.coord_for(1)).abs() < 1e-4);
        for id in 0..3 {
            let c = assigned.coord_for(id);
            assert!(c > 100.0 && c < 164.0);
        }
    }

    #[test]
    fn co_sourced_bidirectional_fanout_shares_single_vertical_bus() {
        let mut reqs = vec![
            ChannelRequest {
                hop_id: 0,
                channel: 0,
                src_s: 100.0,
                tgt_s: 20.0, // up
                dir: 0,
            },
            ChannelRequest {
                hop_id: 1,
                channel: 0,
                src_s: 100.0,
                tgt_s: 180.0, // down
                dir: 0,
            },
        ];
        let bounds = vec![(0.0, 100.0), (164.0, 264.0)];
        let assigned = ChannelAssignment::solve(&mut reqs, &bounds, &[], true, 12.0);
        assert!((assigned.coord_for(0) - assigned.coord_for(1)).abs() < 1e-4);
    }
}

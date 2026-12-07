//! Direction-aware Left-Edge orthogonal channel track allocator
//! (Hashimoto & Stevens 1971; Sander 2004).
//!
//! Assigns centered tracks strictly inside each layer-to-layer gap while honoring
//! the Vertical Constraint Graph (VCG) ordering for upward (`tgt_s < src_s`) and
//! downward (`tgt_s > src_s`) hops so non-crossing 1-to-N fan-outs and N-to-1
//! fan-ins route with **zero** unnecessary orthogonal segment crossings.

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::math::EPS;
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

/// Assigned world primary-axis track coordinate for every inter-layer hop.
pub(super) struct ChannelAssignment {
    track_coords: Vec<f32>,
}

impl ChannelAssignment {
    /// Solve crossing-minimizing directional channel track assignment in-place across `0..channel_count`.
    pub(super) fn solve(
        requests: &mut [ChannelRequest],
        layer_primary_bounds: &[(f32, f32)],
        edge_spacing: f32,
    ) -> Self {
        let channel_count = layer_primary_bounds.len().saturating_sub(1);
        let mut track_coords = vec![0.0_f32; requests.len()];

        // Classify each hop in-place and negate downward hops so both directions share one VCG order.
        for req in requests.iter_mut() {
            if req.tgt_s + EPS < req.src_s {
                req.dir = 1;
            } else if req.tgt_s > req.src_s + EPS {
                req.dir = 2;
                req.src_s = -req.src_s;
                req.tgt_s = -req.tgt_s;
            } else {
                req.dir = 0;
            }
        }

        // Single flat sort replaces `Vec<Vec<ChannelRequest>>` + per-channel `up`/`down` allocations.
        sort_by(requests, |a, b| {
            a.channel
                .cmp(&b.channel)
                .then_with(|| a.dir.cmp(&b.dir))
                .then_with(|| crate::geom::math::cmp_f32(a.tgt_s, b.tgt_s))
                .then_with(|| crate::geom::math::cmp_f32(a.src_s, b.src_s))
                .then_with(|| a.hop_id.cmp(&b.hop_id))
        });

        let mut ends: Vec<f32> = Vec::new();
        let mut assigned: Vec<(u32, u32)> = Vec::new();
        let mut i = 0;
        while i < requests.len() {
            let ch = requests[i].channel;
            let mut j = i + 1;
            while j < requests.len() && requests[j].channel == ch {
                j += 1;
            }
            if ch < channel_count {
                let (gap_lo, gap_hi, forward) =
                    channel_gap(layer_primary_bounds[ch], layer_primary_bounds[ch + 1]);
                let center = (gap_lo + gap_hi) * 0.5;
                let gap_span = (gap_hi - gap_lo).max(0.0);

                assigned.clear();
                let mut cur = i;
                while cur < j && requests[cur].dir == 0 {
                    track_coords[requests[cur].hop_id] = center;
                    cur += 1;
                }
                let up_start = cur;
                while cur < j && requests[cur].dir == 1 {
                    cur += 1;
                }
                let down_start = cur;

                let (up_tracks, up_min, up_max) =
                    pack_sorted_upward(&requests[up_start..down_start], &mut ends, &mut assigned);
                let split = assigned.len();
                let (down_tracks, neg_down_max, neg_down_min) =
                    pack_sorted_upward(&requests[down_start..j], &mut ends, &mut assigned);
                let (down_min, down_max) = (-neg_down_min, -neg_down_max);

                let spans_overlap = up_tracks > 0
                    && down_tracks > 0
                    && up_max > down_min + EPS
                    && down_max > up_min + EPS;
                let down_offset = if spans_overlap { up_tracks } else { 0 };
                let track_count = if spans_overlap {
                    (up_tracks + down_tracks).max(1)
                } else {
                    up_tracks.max(down_tracks).max(1)
                };

                let max_safe_step = gap_span / ((track_count + 1) as f32);
                let step = edge_spacing.min(max_safe_step);
                let sign = if forward { 1.0_f32 } else { -1.0_f32 };

                for (idx, &(hop_id, t_idx)) in assigned.iter().enumerate() {
                    let eff = (t_idx as usize) + if idx >= split { down_offset } else { 0 };
                    let offset = ((eff as f32) - ((track_count as f32 - 1.0) * 0.5)) * step;
                    track_coords[hop_id as usize] = center + sign * offset;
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

/// Direction-aware VCG track packer for pre-sorted hops normalized to `tgt_s < src_s`.
/// Returns `(tracks_used, min_lo, max_hi)`.
#[inline(never)]
fn pack_sorted_upward(
    items: &[ChannelRequest],
    ends: &mut Vec<f32>,
    out: &mut Vec<(u32, u32)>,
) -> (usize, f32, f32) {
    ends.clear();
    if items.is_empty() {
        return (0, f32::INFINITY, f32::NEG_INFINITY);
    }

    let mut min_lo = f32::INFINITY;
    let mut max_hi = f32::NEG_INFINITY;

    for item in items {
        let lo = item.tgt_s;
        let hi = item.src_s;
        min_lo = min_lo.min(lo);
        max_hi = max_hi.max(hi);

        let mut chosen = 0_usize;
        for (r, &end) in ends.iter().enumerate().rev() {
            if end + EPS >= lo {
                chosen = r + 1;
                break;
            }
        }
        if chosen == ends.len() {
            ends.push(hi);
        } else if hi > ends[chosen] {
            ends[chosen] = hi;
        }
        out.push((item.hop_id as u32, chosen as u32));
    }

    (ends.len(), min_lo, max_hi)
}

/// Compute `(gap_lo, gap_hi, forward)` between adjacent layer primary bounds `a` and `b`.
/// `forward` is `true` when layer `a` precedes layer `b` along increasing world coordinates.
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
        let assigned = ChannelAssignment::solve(&mut reqs, &bounds, 12.0);

        // Hops 0 and 1 overlap -> distinct tracks strictly inside (100, 164),
        // with downward hop 1 (lower target 50) placed left of hop 0 (target 40) to avoid crossings.
        assert!(assigned.coord_for(1) < assigned.coord_for(0));
        // Hop 2 ([60, 90]) is disjoint from Hop 1 ([10, 50]) -> reuses track 0!
        assert!((assigned.coord_for(2) - assigned.coord_for(1)).abs() < 1e-4);
        for id in 0..3 {
            let c = assigned.coord_for(id);
            assert!(c > 100.0 && c < 164.0);
        }
    }
}

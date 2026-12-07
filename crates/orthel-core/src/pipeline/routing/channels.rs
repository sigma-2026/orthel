//! Left-Edge interval-graph channel track allocator (Hashimoto & Stevens 1971; Sander 2004).
//!
//! Packs non-overlapping inter-layer segment intervals onto shared tracks while
//! assigning distinct centered coordinates strictly inside each layer-to-layer gap
//! whenever intervals overlap.

use alloc::vec;
use alloc::vec::Vec;

use crate::geom::math::EPS;
use crate::index::sort::sort_by;

/// A single inter-layer hop requesting a track inside `channel` spanning `[lo, hi]`
/// along the secondary axis.
#[derive(Debug, Clone, Copy)]
pub(super) struct ChannelRequest {
    pub(super) hop_id: usize,
    pub(super) channel: usize,
    pub(super) lo: f32,
    pub(super) hi: f32,
}

/// Assigned world primary-axis track coordinate for every inter-layer hop.
pub(super) struct ChannelAssignment {
    track_coords: Vec<f32>,
}

impl ChannelAssignment {
    /// Solve Left-Edge track assignment across all channels `0..channel_count`.
    pub(super) fn solve(
        requests: &[ChannelRequest],
        layer_primary_bounds: &[(f32, f32)],
        edge_spacing: f32,
    ) -> Self {
        let channel_count = layer_primary_bounds.len().saturating_sub(1);
        let mut by_channel: Vec<Vec<ChannelRequest>> = vec![Vec::new(); channel_count];
        for &req in requests {
            if req.channel < channel_count {
                by_channel[req.channel].push(req);
            }
        }

        let mut track_coords = vec![0.0_f32; requests.len()];

        for (ch, mut items) in by_channel.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            let (gap_lo, gap_hi) =
                channel_gap(layer_primary_bounds[ch], layer_primary_bounds[ch + 1]);
            let center = (gap_lo + gap_hi) * 0.5;
            let gap_span = (gap_hi - gap_lo).max(0.0);

            // Greedy Left-Edge packing: sort ascending by interval start, then end.
            sort_by(&mut items, |a, b| {
                a.lo.total_cmp(&b.lo)
                    .then_with(|| a.hi.total_cmp(&b.hi))
                    .then_with(|| a.hop_id.cmp(&b.hop_id))
            });

            let mut track_ends: Vec<f32> = Vec::new();
            let mut assigned_track: Vec<(usize, usize)> = Vec::with_capacity(items.len());

            for item in &items {
                let mut chosen = None;
                for (t_idx, end) in track_ends.iter_mut().enumerate() {
                    if *end + EPS < item.lo {
                        *end = item.hi;
                        chosen = Some(t_idx);
                        break;
                    }
                }
                let t_idx = if let Some(t) = chosen {
                    t
                } else {
                    let t = track_ends.len();
                    track_ends.push(item.hi);
                    t
                };
                assigned_track.push((item.hop_id, t_idx));
            }

            let track_count = track_ends.len().max(1);
            let max_safe_step = gap_span / ((track_count + 1) as f32);
            let step = edge_spacing.min(max_safe_step);

            for (hop_id, t_idx) in assigned_track {
                let offset = ((t_idx as f32) - ((track_count as f32 - 1.0) * 0.5)) * step;
                track_coords[hop_id] = center + offset;
            }
        }

        Self { track_coords }
    }

    #[inline]
    pub(super) fn coord_for(&self, hop_id: usize) -> f32 {
        self.track_coords[hop_id]
    }
}

/// Compute the open world gap `[lo, hi]` between adjacent layer primary bounds `a` and `b`.
fn channel_gap(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    if a.1 <= b.0 {
        (a.1, b.0)
    } else if b.1 <= a.0 {
        (b.1, a.0)
    } else {
        let mid = ((a.0 + a.1) * 0.5 + (b.0 + b.1) * 0.5) * 0.5;
        (mid, mid)
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn left_edge_packs_disjoint_intervals_and_separates_overlapping_ones() {
        let reqs = vec![
            ChannelRequest {
                hop_id: 0,
                channel: 0,
                lo: 0.0,
                hi: 40.0,
            },
            ChannelRequest {
                hop_id: 1,
                channel: 0,
                lo: 10.0,
                hi: 50.0,
            },
            ChannelRequest {
                hop_id: 2,
                channel: 0,
                lo: 60.0,
                hi: 90.0,
            },
        ];
        let bounds = vec![(0.0, 100.0), (164.0, 264.0)];
        let assigned = ChannelAssignment::solve(&reqs, &bounds, 12.0);

        // Hops 0 and 1 overlap -> distinct tracks strictly inside (100, 164).
        assert!((assigned.coord_for(0) - assigned.coord_for(1)).abs() > 1.0);
        // Hop 2 is disjoint from Hop 0 -> reuses track 0!
        assert!((assigned.coord_for(2) - assigned.coord_for(0)).abs() < 1e-4);
        for id in 0..3 {
            let c = assigned.coord_for(id);
            assert!(c > 100.0 && c < 164.0);
        }
    }
}

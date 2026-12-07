//! Stage 1: Clean-room Greedy Feedback Arc Set cycle breaking.
//!
//! Based on Eades, Lin, & Smyth (1993), "A Fast and Effective Heuristic for the
//! Feedback Arc Set Problem" (Information Processing Letters), using `O(V + E)`
//! sink/source queues for linear-time DAG peeling on 1,000+ node graphs.

use alloc::vec;
use alloc::vec::Vec;

use crate::index::Csr;
use crate::model::Edge;

use super::ir::{AcyclicGraph, PipelineContext, WorkingEdge};
use super::traits::CycleBreaker;

/// Default Stage 1 strategy: Greedy Feedback Arc Set (Eades–Lin–Smyth 1993).
#[derive(Debug, Clone, Copy, Default)]
pub struct GreedyFasCycleBreaker;

impl CycleBreaker for GreedyFasCycleBreaker {
    fn break_cycles(&self, ctx: &PipelineContext<'_>) -> AcyclicGraph {
        break_cycles_greedy_fas(ctx.graph.nodes.len(), &ctx.graph.edges)
    }
}

/// Break cycles by computing a linear node ordering and reversing backward edges.
///
/// Self-loops are preserved and marked `is_self_loop = true` without altering DAG acyclicity.
pub(crate) fn break_cycles_greedy_fas(node_count: usize, edges: &[Edge]) -> AcyclicGraph {
    let mut out_deg = vec![0_usize; node_count];
    let mut in_deg = vec![0_usize; node_count];

    for edge in edges {
        let u = edge.source_node as usize;
        let v = edge.target_node as usize;
        if u != v {
            out_deg[u] += 1;
            in_deg[v] += 1;
        }
    }

    let (mut out_adj, mut out_cur) = Csr::allocate(&out_deg, 0_usize);
    let (mut in_adj, mut in_cur) = Csr::allocate(&in_deg, 0_usize);
    for edge in edges {
        let u = edge.source_node as usize;
        let v = edge.target_node as usize;
        if u != v {
            out_adj.push_at(&mut out_cur, u, v);
            in_adj.push_at(&mut in_cur, v, u);
        }
    }

    let mut active = vec![true; node_count];
    let mut remaining = node_count;
    let mut left_seq = Vec::with_capacity(node_count);
    let mut right_seq = Vec::with_capacity(node_count);

    let mut sinks: Vec<usize> = Vec::new();
    let mut sources: Vec<usize> = Vec::new();
    for u in 0..node_count {
        if out_deg[u] == 0 {
            sinks.push(u);
        } else if in_deg[u] == 0 {
            sources.push(u);
        }
    }

    while remaining > 0 {
        while let Some(u) = sinks.pop() {
            if !active[u] || out_deg[u] != 0 {
                continue;
            }
            active[u] = false;
            remaining -= 1;
            right_seq.push(u);
            for &pred in in_adj.row(u) {
                if active[pred] {
                    out_deg[pred] -= 1;
                    if out_deg[pred] == 0 {
                        sinks.push(pred);
                    }
                }
            }
        }

        while let Some(u) = sources.pop() {
            if !active[u] || in_deg[u] != 0 {
                continue;
            }
            active[u] = false;
            remaining -= 1;
            left_seq.push(u);
            for &succ in out_adj.row(u) {
                if active[succ] {
                    in_deg[succ] -= 1;
                    if in_deg[succ] == 0 {
                        sources.push(succ);
                    }
                }
            }
        }

        if remaining > 0 && sinks.is_empty() && sources.is_empty() {
            let best_u = pick_max_net_outflow(node_count, &active, &out_deg, &in_deg);
            active[best_u] = false;
            remaining -= 1;
            left_seq.push(best_u);
            for &succ in out_adj.row(best_u) {
                if active[succ] {
                    in_deg[succ] -= 1;
                    if in_deg[succ] == 0 {
                        sources.push(succ);
                    }
                }
            }
            for &pred in in_adj.row(best_u) {
                if active[pred] {
                    out_deg[pred] -= 1;
                    if out_deg[pred] == 0 {
                        sinks.push(pred);
                    }
                }
            }
        }
    }

    right_seq.reverse();
    left_seq.extend(right_seq);

    let mut rank = vec![0_usize; node_count];
    for (pos, &node_idx) in left_seq.iter().enumerate() {
        rank[node_idx] = pos;
    }

    orient_edges(edges, &rank)
}

/// Pick the active node maximizing `out_deg[u] - in_deg[u]` without signed wrapping.
fn pick_max_net_outflow(
    node_count: usize,
    active: &[bool],
    out_deg: &[usize],
    in_deg: &[usize],
) -> usize {
    let mut best_u = 0;
    let mut has_best = false;
    let mut best_out = 0_usize;
    let mut best_in = 0_usize;

    for u in 0..node_count {
        if !active[u] {
            continue;
        }
        if !has_best || out_deg[u] + best_in > best_out + in_deg[u] {
            best_u = u;
            best_out = out_deg[u];
            best_in = in_deg[u];
            has_best = true;
        }
    }
    best_u
}

fn orient_edges(edges: &[Edge], rank: &[usize]) -> AcyclicGraph {
    let mut working = Vec::with_capacity(edges.len());
    let mut reversed_count = 0_u32;

    for (idx, edge) in edges.iter().enumerate() {
        let u = edge.source_node as usize;
        let v = edge.target_node as usize;
        if u == v {
            working.push(WorkingEdge {
                original_index: idx,
                source: u,
                target: v,
                reversed: false,
                is_self_loop: true,
            });
        } else if rank[u] < rank[v] {
            working.push(WorkingEdge {
                original_index: idx,
                source: u,
                target: v,
                reversed: false,
                is_self_loop: false,
            });
        } else {
            reversed_count += 1;
            working.push(WorkingEdge {
                original_index: idx,
                source: v,
                target: u,
                reversed: true,
                is_self_loop: false,
            });
        }
    }

    AcyclicGraph {
        edges: working,
        reversed_count,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn dag_has_zero_reversals_and_preserves_self_loops() {
        let edges = vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2), Edge::new(2, 1, 1)];
        let acyclic = break_cycles_greedy_fas(3, &edges);
        assert_eq!(acyclic.reversed_count, 0);
        assert!(acyclic.edges[2].is_self_loop);
    }

    #[test]
    fn three_cycle_breaks_with_minimal_single_reversal() {
        let edges = vec![Edge::new(0, 0, 1), Edge::new(1, 1, 2), Edge::new(2, 2, 0)];
        let acyclic = break_cycles_greedy_fas(3, &edges);
        assert_eq!(acyclic.reversed_count, 1);
    }
}

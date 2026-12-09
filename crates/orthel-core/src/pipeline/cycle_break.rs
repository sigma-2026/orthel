//! Stage 1: Clean-room SCC-aware Greedy Feedback Arc Set cycle breaking.
//!
//! Combines:
//! - Tarjan's linear-time Strongly Connected Components (1972) so inter-SCC DAG edges
//!   are never accidentally reversed
//! - Eades, Lin, & Smyth (1993) Greedy FAS within each non-trivial SCC
//! - Bounded 1-opt rank-relocation refinement within each SCC to further minimize
//!   long backward feedback arcs (which directly drive downstream crossing counts)

use alloc::vec;
use alloc::vec::Vec;

use crate::index::Csr;
use crate::model::{Edge, Group, Node};

use super::ir::{AcyclicGraph, PipelineContext, WorkingEdge};
use super::traits::CycleBreaker;

/// Default Stage 1 strategy: SCC-aware Greedy Feedback Arc Set + 1-opt refinement.
#[derive(Debug, Clone, Copy, Default)]
pub struct GreedyFasCycleBreaker;

impl CycleBreaker for GreedyFasCycleBreaker {
    fn break_cycles(&self, ctx: &PipelineContext<'_>) -> AcyclicGraph {
        let has_groups = ctx.graph.nodes.iter().any(|n| n.group_id.is_some());
        let group_ctx =
            has_groups.then_some((ctx.graph.nodes.as_slice(), ctx.graph.groups.as_slice()));
        break_cycles_inner(ctx.graph.nodes.len(), &ctx.graph.edges, group_ctx)
    }
}

/// Break cycles by computing a linear node ordering and reversing backward edges.
///
/// Self-loops are preserved and marked `is_self_loop = true` without altering DAG acyclicity.
#[cfg(test)]
pub(crate) fn break_cycles_greedy_fas(node_count: usize, edges: &[Edge]) -> AcyclicGraph {
    break_cycles_inner(node_count, edges, None)
}

#[inline(never)]
fn break_cycles_inner(
    node_count: usize,
    edges: &[Edge],
    group_ctx: Option<(&[Node], &[Group])>,
) -> AcyclicGraph {
    if node_count == 0 {
        return AcyclicGraph {
            edges: Vec::new(),
            reversed_count: 0,
        };
    }

    let mut out_deg = vec![0_usize; node_count];
    for edge in edges {
        let u = edge.source_node as usize;
        let v = edge.target_node as usize;
        if u != v {
            out_deg[u] += 1;
        }
    }
    let (mut out_adj, mut out_cur) = Csr::allocate(&out_deg, 0_usize);
    for edge in edges {
        let u = edge.source_node as usize;
        let v = edge.target_node as usize;
        if u != v {
            out_adj.push_at(&mut out_cur, u, v);
        }
    }

    // Iterative Tarjan SCC decomposition (returns components in reverse topological order).
    let sccs = tarjan_sccs(node_count, &out_adj);

    let mut rank = vec![0_usize; node_count];
    let mut next_rank = 0_usize;
    let mut local_id = vec![usize::MAX; node_count];

    // Process SCCs in forward topological order (reverse of Tarjan emission order).
    for comp in sccs.iter().rev() {
        if comp.len() == 1 {
            rank[comp[0]] = next_rank;
            next_rank += 1;
            continue;
        }

        let k = comp.len();
        for (i, &u) in comp.iter().enumerate() {
            local_id[u] = i;
        }

        // Collect intra-SCC directed edges.
        let mut sub_edges: Vec<(usize, usize)> = Vec::new();
        for &u in comp {
            let lu = local_id[u];
            for &v in out_adj.row(u) {
                let lv = local_id[v];
                if lv != usize::MAX && lu != lv {
                    sub_edges.push((lu, lv));
                }
            }
        }

        let order = group_ctx
            .and_then(|(nodes, groups)| group_aware_scc_order(comp, &sub_edges, nodes, groups))
            .unwrap_or_else(|| fas_order_opt(k, &sub_edges, 128));

        for &lu in &order {
            rank[comp[lu]] = next_rank;
            next_rank += 1;
        }
        for &u in comp {
            local_id[u] = usize::MAX;
        }
    }

    orient_edges(edges, &rank)
}

#[inline(never)]
fn fas_order_opt(n: usize, edges: &[(usize, usize)], opt_lim: usize) -> Vec<usize> {
    let mut ord = greedy_fas_order(n, edges);
    if n <= opt_lim {
        refine_fas_order_1opt(n, edges, &mut ord);
    }
    ord
}

/// Partition an SCC containing grouped nodes into root-group blocks so cyclic
/// inter-group dependencies break cleanly at group boundaries rather than interleaving
/// groups across layers.
#[inline(never)]
fn group_aware_scc_order(
    comp: &[usize],
    sub_edges: &[(usize, usize)],
    nodes: &[Node],
    groups: &[Group],
) -> Option<Vec<usize>> {
    let k = comp.len();
    let mut root_keys: Vec<u32> = Vec::new();
    let mut block_of = vec![usize::MAX; k];

    for (lu, &u) in comp.iter().enumerate() {
        if let Some(gid) = nodes[u].group_id {
            let rg = super::placement::groups::root_group(groups, gid);
            let pos = root_keys
                .iter()
                .position(|&key| key == rg)
                .unwrap_or_else(|| {
                    root_keys.push(rg);
                    root_keys.len() - 1
                });
            block_of[lu] = pos;
        }
    }
    if root_keys.is_empty() {
        return None;
    }

    let mut bcount = root_keys.len();
    for b in &mut block_of {
        if *b == usize::MAX {
            *b = bcount;
            bcount += 1;
        }
    }
    if bcount < 2 {
        return None;
    }

    let mut block_edges: Vec<(usize, usize)> = Vec::new();
    for &(lu, lv) in sub_edges {
        let (ba, bb) = (block_of[lu], block_of[lv]);
        if ba != bb {
            block_edges.push((ba, bb));
        }
    }
    let block_order = fas_order_opt(bcount, &block_edges, 64);

    let mut member_pos = vec![0_usize; k];
    let mut order = Vec::with_capacity(k);
    let mut members: Vec<usize> = Vec::new();
    let mut intra: Vec<(usize, usize)> = Vec::new();
    for &b in &block_order {
        members.clear();
        for (lu, &blk) in block_of.iter().enumerate() {
            if blk == b {
                member_pos[lu] = members.len();
                members.push(lu);
            }
        }
        if members.len() == 1 {
            order.push(members[0]);
            continue;
        }
        intra.clear();
        for &(lu, lv) in sub_edges {
            if block_of[lu] == b && block_of[lv] == b {
                intra.push((member_pos[lu], member_pos[lv]));
            }
        }
        for &pos in &fas_order_opt(members.len(), &intra, 128) {
            order.push(members[pos]);
        }
    }
    Some(order)
}

/// Iterative Tarjan SCC algorithm (no recursion stack overflow on 2,000+ node chains).
#[inline(never)]
fn tarjan_sccs(node_count: usize, out_adj: &Csr<usize>) -> Vec<Vec<usize>> {
    let mut index = vec![0_u32; node_count];
    let mut lowlink = vec![0_u32; node_count];
    let mut on_stack = vec![false; node_count];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(node_count);
    let mut call_stack: Vec<(usize, usize)> = Vec::new();
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut timer = 0_u32;

    for start in 0..node_count {
        if index[start] != 0 {
            continue;
        }
        timer += 1;
        index[start] = timer;
        lowlink[start] = timer;
        on_stack[start] = true;
        tarjan_stack.push(start);
        call_stack.push((start, 0));

        while let Some((u, edge_pos)) = call_stack.last_mut() {
            let u_val = *u;
            let row = out_adj.row(u_val);
            if *edge_pos < row.len() {
                let v = row[*edge_pos];
                *edge_pos += 1;
                if index[v] == 0 {
                    timer += 1;
                    index[v] = timer;
                    lowlink[v] = timer;
                    on_stack[v] = true;
                    tarjan_stack.push(v);
                    call_stack.push((v, 0));
                } else if on_stack[v] && index[v] < lowlink[u_val] {
                    lowlink[u_val] = index[v];
                }
            } else {
                call_stack.pop();
                if let Some(&(parent, _)) = call_stack.last() {
                    if lowlink[u_val] < lowlink[parent] {
                        lowlink[parent] = lowlink[u_val];
                    }
                }
                if lowlink[u_val] == index[u_val] {
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        comp.push(w);
                        if w == u_val {
                            break;
                        }
                    }
                    // Keep deterministic ascending node order inside trivial/initial SCCs.
                    comp.reverse();
                    sccs.push(comp);
                }
            }
        }
    }

    sccs
}

#[inline(never)]
fn build_dir_csr(
    n: usize,
    edges: &[(usize, usize)],
) -> (Csr<usize>, Csr<usize>, Vec<usize>, Vec<usize>) {
    let mut out_deg = vec![0_usize; n];
    let mut in_deg = vec![0_usize; n];
    for &(u, v) in edges {
        out_deg[u] += 1;
        in_deg[v] += 1;
    }
    let (mut out_adj, mut out_cur) = Csr::allocate(&out_deg, 0_usize);
    let (mut in_adj, mut in_cur) = Csr::allocate(&in_deg, 0_usize);
    for &(u, v) in edges {
        out_adj.push_at(&mut out_cur, u, v);
        in_adj.push_at(&mut in_cur, v, u);
    }
    (out_adj, in_adj, out_deg, in_deg)
}

/// Eades–Lin–Smyth (1993) linear-time Greedy FAS ordering on a single SCC.
#[inline(never)]
fn greedy_fas_order(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let (out_adj, in_adj, mut out_deg, mut in_deg) = build_dir_csr(n, edges);

    let mut active = vec![true; n];
    let mut remaining = n;
    let mut left_seq = Vec::with_capacity(n);
    let mut right_seq = Vec::with_capacity(n);

    let mut sinks: Vec<usize> = Vec::new();
    let mut sources: Vec<usize> = Vec::new();
    for u in 0..n {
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
            peel_neighbors(&in_adj, u, &active, &mut out_deg, &mut sinks);
        }

        while let Some(u) = sources.pop() {
            if !active[u] || in_deg[u] != 0 {
                continue;
            }
            active[u] = false;
            remaining -= 1;
            left_seq.push(u);
            peel_neighbors(&out_adj, u, &active, &mut in_deg, &mut sources);
        }

        if remaining > 0 && sinks.is_empty() && sources.is_empty() {
            let best_u = pick_max_net_outflow(n, &active, &out_deg, &in_deg);
            active[best_u] = false;
            remaining -= 1;
            left_seq.push(best_u);
            peel_neighbors(&out_adj, best_u, &active, &mut in_deg, &mut sources);
            peel_neighbors(&in_adj, best_u, &active, &mut out_deg, &mut sinks);
        }
    }

    right_seq.reverse();
    left_seq.extend(right_seq);
    left_seq
}

/// 1-opt relocation refinement: slides each vertex to the exact rank position in
/// `0..n` that strictly minimizes the number of reversed feedback arcs in the SCC.
#[inline(never)]
fn refine_fas_order_1opt(n: usize, edges: &[(usize, usize)], order: &mut Vec<usize>) {
    let (out_adj, in_adj, _, _) = build_dir_csr(n, edges);

    let mut pos = vec![0_usize; n];
    for (p, &u) in order.iter().enumerate() {
        pos[u] = p;
    }

    let mut delta = vec![0_i32; n + 1];
    for _round in 0..4 {
        let mut improved = false;
        for u in 0..n {
            let cur_p = pos[u];
            // Compute net cost change if `u` is inserted at slot `k` (among the other n-1 nodes).
            // Prefix delta[k] counts (incoming from >= k) + (outgoing to < k).
            for d in &mut delta[..n] {
                *d = 0;
            }
            let mut base_rev = 0_i32;
            for &v in out_adj.row(u) {
                let pv = pos[v];
                let slot = if pv < cur_p { pv } else { pv - 1 };
                // Outgoing edge (u -> v) is reversed whenever u is placed AFTER v (k > slot).
                delta[slot + 1] += 1;
                if cur_p > pv {
                    base_rev += 1;
                }
            }
            for &v in in_adj.row(u) {
                let pv = pos[v];
                let slot = if pv < cur_p { pv } else { pv - 1 };
                // Incoming edge (v -> u) is reversed whenever u is placed BEFORE v (k <= slot).
                delta[0] += 1;
                delta[slot + 1] -= 1;
                if cur_p < pv {
                    base_rev += 1;
                }
            }

            let mut acc = 0_i32;
            let mut best_k = cur_p;
            let mut best_rev = base_rev;
            for (k, &dv) in delta[..n].iter().enumerate() {
                acc += dv;
                if acc < best_rev {
                    best_rev = acc;
                    best_k = k;
                }
            }

            if best_k != cur_p {
                let node = order.remove(cur_p);
                order.insert(best_k, node);
                let lo = cur_p.min(best_k);
                let hi = cur_p.max(best_k);
                for (p, &w) in order[lo..=hi].iter().enumerate() {
                    pos[w] = lo + p;
                }
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
}

#[inline(never)]
fn peel_neighbors(
    adj: &Csr<usize>,
    u: usize,
    active: &[bool],
    deg: &mut [usize],
    queue: &mut Vec<usize>,
) {
    for &nbr in adj.row(u) {
        if active[nbr] {
            deg[nbr] -= 1;
            if deg[nbr] == 0 {
                queue.push(nbr);
            }
        }
    }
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
        let is_self_loop = u == v;
        let reversed = !is_self_loop && rank[u] >= rank[v];
        if reversed {
            reversed_count += 1;
        }
        working.push(WorkingEdge {
            original_index: idx,
            source: if reversed { v } else { u },
            target: if reversed { u } else { v },
            reversed,
            is_self_loop,
        });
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

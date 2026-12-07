//! Stage 2: Clean-room proper topological layer assignment with dummy-node chains.
//!
//! Provides two strategies:
//! - [`NetworkSimplexLayerer`] (default): Optimal minimum total weighted edge-span
//!   layering per Gansner, Koutsofios, North, & Vo (1993), "A Technique for Drawing
//!   Directed Graphs" (IEEE TSE), with iterative stack-safe tree indexing and
//!   layer-width balancing.
//! - [`LongestPathLayerer`]: Fast Kahn longest-path layering with source span tightening.
//!
//! Both strategies split long edges (`layer[target] - layer[source] > 1`) into 1-layer
//! proper `SegmentEdge` chains via Sugiyama (1981) virtual dummy waypoints.

use alloc::vec;
use alloc::vec::Vec;

use crate::index::Csr;
use crate::model::LayeringStrategy;

use super::ir::{AcyclicGraph, LayeredGraph, PipelineContext, SegmentEdge};
use super::traits::LayerAssigner;

/// Default Stage 2 strategy: Network Simplex optimal span-minimizing layerer
/// (Gansner et al. 1993) with layer balancing and Mental-Map tie-breaking.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetworkSimplexLayerer;

/// Fast Stage 2 strategy: Kahn longest-path layering + source span tightening
/// + Sugiyama proper dummy-vertex chain insertion.
#[derive(Debug, Clone, Copy, Default)]
pub struct LongestPathLayerer;

/// Internal single-monomorphization dispatcher for [`crate::layout`].
pub(crate) struct StrategyLayerer(pub(crate) LayeringStrategy);

impl LayerAssigner for StrategyLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        match self.0 {
            LayeringStrategy::NetworkSimplex => NetworkSimplexLayerer.assign_layers(ctx, acyclic),
            LayeringStrategy::LongestPath => LongestPathLayerer.assign_layers(ctx, acyclic),
        }
    }
}

impl LayerAssigner for LongestPathLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        let real_count = ctx.graph.nodes.len();
        let layers = longest_path_ranks(ctx, &acyclic, real_count, true);
        build_proper_layered_graph(acyclic, real_count, layers)
    }
}

impl LayerAssigner for NetworkSimplexLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        let real_count = ctx.graph.nodes.len();
        let has_hints = ctx.graph.nodes.iter().any(|n| n.layer_hint.is_some());
        let initial = longest_path_ranks(ctx, &acyclic, real_count, has_hints);

        if real_count < 2 || has_hints {
            return build_proper_layered_graph(acyclic, real_count, initial);
        }

        let optimized = run_network_simplex(ctx, &acyclic, real_count, initial);
        build_proper_layered_graph(acyclic, real_count, optimized)
    }
}

/// Compute initial feasible topological ranks via Kahn's algorithm.
fn longest_path_ranks(
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    real_count: usize,
    tighten_sources: bool,
) -> Vec<usize> {
    let mut out_deg = vec![0_usize; real_count];
    let mut in_deg = vec![0_usize; real_count];

    for e in &acyclic.edges {
        if !e.is_self_loop {
            out_deg[e.source] += 1;
            in_deg[e.target] += 1;
        }
    }

    let (mut adj, mut cur) = Csr::allocate(&out_deg, 0_usize);
    for e in &acyclic.edges {
        if !e.is_self_loop {
            adj.push_at(&mut cur, e.source, e.target);
        }
    }

    let mut layer_of_node = vec![0_usize; real_count];
    let mut queue: Vec<usize> = Vec::with_capacity(real_count);
    let initial_in_deg = in_deg.clone();

    for (u, node) in ctx.graph.nodes.iter().enumerate() {
        if let Some(hint) = node.layer_hint {
            layer_of_node[u] = hint as usize;
        } else if ctx.options.stability_weight > 0.0 && in_deg[u] == 0 && out_deg[u] == 0 {
            if let Some(prev) = ctx.mental_map.get(node.id) {
                layer_of_node[u] = (prev.layer as usize).min(real_count.saturating_add(64));
            }
        }
        if in_deg[u] == 0 {
            queue.push(u);
        }
    }

    let mut head = 0_usize;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        let next_layer = layer_of_node[u] + 1;
        for &v in adj.row(u) {
            if next_layer > layer_of_node[v] {
                layer_of_node[v] = next_layer;
            }
            in_deg[v] -= 1;
            if in_deg[v] == 0 {
                queue.push(v);
            }
        }
    }

    if tighten_sources {
        for (u, node) in ctx.graph.nodes.iter().enumerate() {
            if node.layer_hint.is_none() && initial_in_deg[u] == 0 && out_deg[u] > 0 {
                if let Some(min_succ_layer) = adj.row(u).iter().map(|&v| layer_of_node[v]).min() {
                    if min_succ_layer > layer_of_node[u] + 1 {
                        layer_of_node[u] = min_succ_layer - 1;
                    }
                }
            }
        }
    }

    if let Some(&min_layer) = layer_of_node.iter().min() {
        if min_layer > 0 {
            for layer in &mut layer_of_node {
                *layer -= min_layer;
            }
        }
    }

    layer_of_node
}

/// Clean-room Gansner–Koutsofios–North–Vo (1993) Network Simplex solver minimizing
/// $\sum_{(u,v)} w(u,v) \cdot (\text{rank}[v] - \text{rank}[u])$ subject to $\text{rank}[v] - \text{rank}[u] \ge 1$.
fn run_network_simplex(
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    n: usize,
    initial: Vec<usize>,
) -> Vec<usize> {
    let mut pairs: Vec<(u32, u32)> = acyclic
        .edges
        .iter()
        .filter(|e| !e.is_self_loop)
        .map(|e| (e.source as u32, e.target as u32))
        .collect();
    if pairs.is_empty() {
        return initial;
    }
    crate::index::sort::sort_ord(&mut pairs);

    // Parallel flat arrays avoid monomorphizing a dedicated `Vec<SimplexEdge>`.
    let mut eu: Vec<usize> = Vec::with_capacity(pairs.len());
    let mut ev: Vec<usize> = Vec::with_capacity(pairs.len());
    let mut ew: Vec<i32> = Vec::with_capacity(pairs.len());
    for (u, v) in pairs {
        let (u, v) = (u as usize, v as usize);
        if let (Some(&lu), Some(&lv)) = (eu.last(), ev.last()) {
            if lu == u && lv == v {
                if let Some(w) = ew.last_mut() {
                    *w = w.saturating_add(1);
                }
                continue;
            }
        }
        eu.push(u);
        ev.push(v);
        ew.push(1);
    }
    let edge_count = eu.len();
    let mut in_tree = vec![false; edge_count];

    // Precompute CSR incidence table & constant per-vertex net outflow `out_weight - in_weight`.
    let mut inc_deg = vec![0_usize; n];
    let mut net = vec![0_i32; n];
    for eidx in 0..edge_count {
        let src = eu[eidx];
        let tgt = ev[eidx];
        let weight = ew[eidx];
        inc_deg[src] += 1;
        inc_deg[tgt] += 1;
        net[src] += weight;
        net[tgt] -= weight;
    }
    let (mut incident, mut inc_cur) = Csr::allocate(&inc_deg, 0_usize);
    for eidx in 0..edge_count {
        incident.push_at(&mut inc_cur, eu[eidx], eidx);
        incident.push_at(&mut inc_cur, ev[eidx], eidx);
    }

    #[allow(clippy::cast_possible_wrap)]
    let mut rank: Vec<i32> = initial.into_iter().map(|r| r as i32).collect();

    // 1. Build a feasible tight spanning tree using an active frontier list (avoids O(K*E) rescans).
    let mut in_tree_node = vec![false; n];
    let mut tree_count = 0_usize;
    let mut tree_adj: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
    let mut frontier: Vec<usize> = Vec::with_capacity(edge_count.min(256));
    let mut bfs_q: Vec<usize> = Vec::with_capacity(n);

    for start in 0..n {
        if in_tree_node[start] {
            continue;
        }
        in_tree_node[start] = true;
        tree_count += 1;
        grow_tight_tree(
            start,
            &eu,
            &ev,
            &mut in_tree,
            &incident,
            &rank,
            &mut in_tree_node,
            &mut tree_count,
            &mut tree_adj,
            &mut frontier,
            &mut bfs_q,
        );

        while tree_count < n {
            // Compact frontier in-place while finding the minimum-slack crossing edge.
            let mut best_edge: Option<(usize, i32, bool)> = None;
            let mut write = 0_usize;
            for read in 0..frontier.len() {
                let eidx = frontier[read];
                let u_in = in_tree_node[eu[eidx]];
                let v_in = in_tree_node[ev[eidx]];
                if u_in == v_in {
                    continue;
                }
                frontier[write] = eidx;
                write += 1;
                let slack = rank[ev[eidx]] - rank[eu[eidx]] - 1;
                if match best_edge {
                    None => true,
                    Some((_, s, _)) => slack < s,
                } {
                    best_edge = Some((eidx, slack, u_in));
                }
            }
            frontier.truncate(write);

            let Some((eidx, slack, u_in)) = best_edge else {
                break;
            };
            if slack != 0 {
                let delta = if u_in { slack } else { -slack };
                for (v, r) in rank.iter_mut().enumerate() {
                    if in_tree_node[v] {
                        *r += delta;
                    }
                }
            }
            let u = eu[eidx];
            let v = ev[eidx];
            let new_node = if u_in { v } else { u };
            in_tree[eidx] = true;
            tree_adj[u].push((v as u32, eidx as u32));
            tree_adj[v].push((u as u32, eidx as u32));
            in_tree_node[new_node] = true;
            tree_count += 1;
            grow_tight_tree(
                new_node,
                &eu,
                &ev,
                &mut in_tree,
                &incident,
                &rank,
                &mut in_tree_node,
                &mut tree_count,
                &mut tree_adj,
                &mut frontier,
                &mut bfs_q,
            );
        }
    }

    // 2. Iterative Network Simplex pivots with reused scratch buffers & cyclical edge search.
    let mut low = vec![0_usize; n];
    let mut lim = vec![0_usize; n];
    let mut parent = vec![usize::MAX; n];
    let mut parent_edge = vec![usize::MAX; n];
    let mut edge_child = vec![0_usize; edge_count];
    let mut postorder = Vec::with_capacity(n);
    let mut sub_net = vec![0_i32; n];
    let mut visited = vec![false; n];
    let mut dfs_stack: Vec<(usize, bool)> = Vec::with_capacity(n * 2);

    let max_pivots = (2 * n).clamp(64, 384);
    let mut enter_cursor = 0_usize;
    let search_cap = (edge_count / 4).max(128);

    for _ in 0..max_pivots {
        index_tree(
            n,
            &tree_adj,
            &mut low,
            &mut lim,
            &mut parent,
            &mut parent_edge,
            &mut edge_child,
            &mut postorder,
            &mut visited,
            &mut dfs_stack,
        );

        for (d, &s) in sub_net.iter_mut().zip(&net) {
            *d = s;
        }
        let mut best_leave = None;
        let mut min_cut = 0_i32;

        for &u in &postorder {
            let p = parent[u];
            if p != usize::MAX {
                sub_net[p] += sub_net[u];
                let eidx = parent_edge[u];
                let tail_in_sub = lim[eu[eidx]] >= low[u] && lim[eu[eidx]] <= lim[u];
                let cut = if tail_in_sub { sub_net[u] } else { -sub_net[u] };
                if cut < min_cut {
                    min_cut = cut;
                    best_leave = Some(eidx);
                }
            }
        }
        let Some(leave_eidx) = best_leave else {
            break;
        };

        let child = edge_child[leave_eidx];
        let c_lo = low[child];
        let c_hi = lim[child];
        let in_sub = |w: usize| lim[w] >= c_lo && lim[w] <= c_hi;
        let tail_in_sub = in_sub(eu[leave_eidx]);

        // Cyclical entering-edge search (Gansner et al. 1993, Section 2.3).
        let mut best_enter = None;
        let mut min_slack = i32::MAX;
        let mut scanned = 0_usize;
        for step in 0..edge_count {
            let fidx = (enter_cursor + step) % edge_count;
            if in_tree[fidx] {
                continue;
            }
            scanned += 1;
            if in_sub(eu[fidx]) != tail_in_sub && in_sub(ev[fidx]) == tail_in_sub {
                let slack = rank[ev[fidx]] - rank[eu[fidx]] - 1;
                if slack < min_slack {
                    min_slack = slack;
                    best_enter = Some(fidx);
                    if slack == 0 {
                        enter_cursor = (fidx + 1) % edge_count;
                        break;
                    }
                }
            }
            if best_enter.is_some() && scanned >= search_cap {
                enter_cursor = (fidx + 1) % edge_count;
                break;
            }
        }
        let Some(enter_eidx) = best_enter else {
            break;
        };

        let (lu, lv) = (eu[leave_eidx], ev[leave_eidx]);
        let (nu, nv) = (eu[enter_eidx], ev[enter_eidx]);
        in_tree[leave_eidx] = false;
        in_tree[enter_eidx] = true;
        tree_adj[lu].retain(|&(_, idx)| idx as usize != leave_eidx);
        tree_adj[lv].retain(|&(_, idx)| idx as usize != leave_eidx);
        tree_adj[nu].push((nv as u32, enter_eidx as u32));
        tree_adj[nv].push((nu as u32, enter_eidx as u32));

        if min_slack != 0 {
            let delta = if tail_in_sub { -min_slack } else { min_slack };
            for (w, r) in rank.iter_mut().enumerate() {
                if in_sub(w) {
                    *r += delta;
                }
            }
        }
    }

    // 3. Normalize minimum rank to 0.
    let min_r = rank.iter().copied().min().unwrap_or(0);
    let mut out: Vec<usize> = rank.into_iter().map(|r| (r - min_r) as usize).collect();

    // 4. Balance equal-in/out-weight nodes across slack intervals to reduce peak layer width.
    balance_layers(ctx, &eu, &ev, &ew, &incident, &mut out);
    out
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn grow_tight_tree(
    seed: usize,
    eu: &[usize],
    ev: &[usize],
    in_tree: &mut [bool],
    incident: &Csr<usize>,
    rank: &[i32],
    in_tree_node: &mut [bool],
    tree_count: &mut usize,
    tree_adj: &mut [Vec<(u32, u32)>],
    frontier: &mut Vec<usize>,
    queue: &mut Vec<usize>,
) {
    queue.clear();
    queue.push(seed);
    let mut head = 0_usize;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        for &eidx in incident.row(u) {
            let a = eu[eidx];
            let b = ev[eidx];
            let other = if a == u { b } else { a };
            if in_tree_node[other] {
                continue;
            }
            if rank[b] - rank[a] == 1 {
                in_tree_node[other] = true;
                *tree_count += 1;
                in_tree[eidx] = true;
                tree_adj[u].push((other as u32, eidx as u32));
                tree_adj[other].push((u as u32, eidx as u32));
                queue.push(other);
            } else {
                frontier.push(eidx);
            }
        }
    }
}

/// Iterative post-order DFS assigning `(low, lim)` intervals, `edge_child`, and `postorder`.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn index_tree(
    n: usize,
    tree_adj: &[Vec<(u32, u32)>],
    low: &mut [usize],
    lim: &mut [usize],
    parent: &mut [usize],
    parent_edge: &mut [usize],
    edge_child: &mut [usize],
    postorder: &mut Vec<usize>,
    visited: &mut [bool],
    stack: &mut Vec<(usize, bool)>,
) {
    parent.fill(usize::MAX);
    parent_edge.fill(usize::MAX);
    visited.fill(false);
    postorder.clear();
    stack.clear();
    let mut timer = 0_usize;

    for root in 0..n {
        if visited[root] {
            continue;
        }
        visited[root] = true;
        stack.push((root, false));
        while let Some((u, exiting)) = stack.pop() {
            if exiting {
                lim[u] = timer;
                timer += 1;
                postorder.push(u);
                if parent_edge[u] != usize::MAX {
                    edge_child[parent_edge[u]] = u;
                }
            } else {
                low[u] = timer;
                stack.push((u, true));
                for &(nbr, eidx) in &tree_adj[u] {
                    let nbr = nbr as usize;
                    if !visited[nbr] {
                        visited[nbr] = true;
                        parent[nbr] = u;
                        parent_edge[nbr] = eidx as usize;
                        stack.push((nbr, false));
                    }
                }
            }
        }
    }
}

/// Balance nodes with equal incoming and outgoing edge weights across their feasible
/// layer range to reduce peak layer width (Gansner et al. 1993, Section 2.4).
#[inline(never)]
fn balance_layers(
    ctx: &PipelineContext<'_>,
    eu: &[usize],
    ev: &[usize],
    ew: &[i32],
    incident: &Csr<usize>,
    rank: &mut [usize],
) {
    let max_layer = rank.iter().copied().max().unwrap_or(0);
    if max_layer == 0 {
        return;
    }
    let mut layer_sizes = vec![0_usize; max_layer + 1];
    for &r in rank.iter() {
        layer_sizes[r] += 1;
    }

    for u in 0..rank.len() {
        let mut in_w = 0_i32;
        let mut out_w = 0_i32;
        let mut lo = 0_usize;
        let mut hi = max_layer;

        for &eidx in incident.row(u) {
            if ev[eidx] == u {
                in_w += ew[eidx];
                lo = lo.max(rank[eu[eidx]] + 1);
            } else {
                out_w += ew[eidx];
                hi = hi.min(rank[ev[eidx]].saturating_sub(1));
            }
        }

        if in_w == out_w && lo < hi {
            let cur = rank[u];
            let mm_layer = (ctx.options.stability_weight > 0.0)
                .then(|| {
                    ctx.mental_map
                        .get(ctx.graph.nodes[u].id)
                        .map(|p| p.layer as usize)
                })
                .flatten();

            let mut best_l = cur;
            let mut best_count = layer_sizes[cur].saturating_sub(1);
            for (cand, &cnt) in layer_sizes.iter().enumerate().take(hi + 1).skip(lo) {
                let eff = if cand == cur {
                    cnt.saturating_sub(1)
                } else {
                    cnt
                };
                let prefer_mm = eff == best_count
                    && mm_layer.is_some_and(|ml| cand.abs_diff(ml) < best_l.abs_diff(ml));
                if eff < best_count || prefer_mm {
                    best_count = eff;
                    best_l = cand;
                }
            }
            if best_l != cur {
                layer_sizes[cur] -= 1;
                layer_sizes[best_l] += 1;
                rank[u] = best_l;
            }
        }
    }
}

/// Insert virtual dummy waypoints for every edge with `layer[target] - layer[source] > 1`.
fn build_proper_layered_graph(
    acyclic: AcyclicGraph,
    real_node_count: usize,
    mut layer_of_node: Vec<usize>,
) -> LayeredGraph {
    let layer_count = layer_of_node.iter().copied().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); layer_count];
    for (node_idx, &layer_idx) in layer_of_node.iter().enumerate() {
        layers[layer_idx].push(node_idx);
    }

    let edge_count = acyclic.edges.len();
    let mut segment_edges = Vec::with_capacity(edge_count);
    let mut edge_chains: Vec<Vec<usize>> = vec![Vec::new(); edge_count];

    for we in &acyclic.edges {
        if we.is_self_loop {
            continue;
        }
        let l_src = layer_of_node[we.source];
        let l_tgt = layer_of_node[we.target];
        if l_tgt <= l_src + 1 {
            if l_tgt == l_src + 1 {
                segment_edges.push(SegmentEdge {
                    original_edge_index: we.original_index,
                    source: we.source,
                    target: we.target,
                    is_inner_segment: false,
                });
            }
            continue;
        }

        let span = l_tgt - l_src;
        let mut chain = Vec::with_capacity(span - 1);
        let mut prev_v = we.source;

        for (intermediate_layer, layer_vec) in
            layers.iter_mut().enumerate().take(l_tgt).skip(l_src + 1)
        {
            let dummy_id = layer_of_node.len();
            layer_of_node.push(intermediate_layer);
            layer_vec.push(dummy_id);
            chain.push(dummy_id);

            segment_edges.push(SegmentEdge {
                original_edge_index: we.original_index,
                source: prev_v,
                target: dummy_id,
                is_inner_segment: prev_v >= real_node_count,
            });
            prev_v = dummy_id;
        }

        segment_edges.push(SegmentEdge {
            original_edge_index: we.original_index,
            source: prev_v,
            target: we.target,
            is_inner_segment: false,
        });
        edge_chains[we.original_index] = chain;
    }

    let total_node_count = layer_of_node.len();
    LayeredGraph {
        acyclic,
        real_node_count,
        total_node_count,
        layers,
        layer_of_node,
        segment_edges,
        edge_chains,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use crate::index::MentalMapIndex;
    use crate::model::{Edge, Graph, LayoutOptions, Node};
    use crate::pipeline::cycle_break::GreedyFasCycleBreaker;
    use crate::pipeline::traits::CycleBreaker;

    use super::*;

    #[test]
    fn splits_long_edge_into_proper_dummy_chain() {
        let graph = Graph {
            nodes: vec![
                Node::new(0, 100.0, 40.0),
                Node::new(1, 100.0, 40.0),
                Node::new(2, 100.0, 40.0),
                Node::new(3, 100.0, 40.0),
            ],
            edges: vec![
                Edge::new(0, 0, 1),
                Edge::new(1, 1, 2),
                Edge::new(2, 2, 3),
                Edge::new(3, 0, 3),
            ],
            ..Graph::default()
        };
        let opts = LayoutOptions::default();
        let mm = MentalMapIndex::from_graph(&graph);
        let ctx = PipelineContext {
            graph: &graph,
            options: &opts,
            mental_map: &mm,
        };
        let acyclic = GreedyFasCycleBreaker.break_cycles(&ctx);
        let layered = LongestPathLayerer.assign_layers(&ctx, acyclic);

        assert_eq!(layered.layer_count(), 4);
        assert_eq!(layered.dummy_count(), 2);
        assert_eq!(layered.edge_chains[3].len(), 2);
    }

    #[test]
    fn network_simplex_strictly_reduces_total_edge_span_vs_longest_path() {
        // Long spine 0->1->2->3->4->5 plus internal branch 0->6->7->5, 6->8->5, 6->9->5.
        // LongestPath leaves 6 at layer 1 (creating 3 long edges to layer 5);
        // NetworkSimplex pulls 6,7,8,9 forward near layer 5 to minimize total edge length!
        let graph = Graph {
            nodes: (0..10).map(|i| Node::new(i, 80.0, 40.0)).collect(),
            edges: vec![
                Edge::new(0, 0, 1),
                Edge::new(1, 1, 2),
                Edge::new(2, 2, 3),
                Edge::new(3, 3, 4),
                Edge::new(4, 4, 5),
                Edge::new(5, 0, 6),
                Edge::new(6, 6, 7),
                Edge::new(7, 7, 5),
                Edge::new(8, 6, 8),
                Edge::new(9, 8, 5),
                Edge::new(10, 6, 9),
                Edge::new(11, 9, 5),
            ],
            ..Graph::default()
        };
        let opts = LayoutOptions::default();
        let mm = MentalMapIndex::from_graph(&graph);
        let ctx = PipelineContext {
            graph: &graph,
            options: &opts,
            mental_map: &mm,
        };

        let ac1 = GreedyFasCycleBreaker.break_cycles(&ctx);
        let lp = LongestPathLayerer.assign_layers(&ctx, ac1);
        let lp_span: usize = graph
            .edges
            .iter()
            .map(|e| {
                lp.layer_of_node[e.target_node as usize] - lp.layer_of_node[e.source_node as usize]
            })
            .sum();

        let ac2 = GreedyFasCycleBreaker.break_cycles(&ctx);
        let ns = NetworkSimplexLayerer.assign_layers(&ctx, ac2);
        let ns_span: usize = graph
            .edges
            .iter()
            .map(|e| {
                ns.layer_of_node[e.target_node as usize] - ns.layer_of_node[e.source_node as usize]
            })
            .sum();

        assert!(
            ns_span < lp_span,
            "NetworkSimplex span ({ns_span}) should strictly beat LongestPath span ({lp_span})"
        );
        assert!(ns.dummy_count() < lp.dummy_count());
    }
}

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
        let real_count = ctx.graph.nodes.len();
        let has_hints = ctx.graph.nodes.iter().any(|n| n.layer_hint.is_some());
        let has_groups = ctx.graph.nodes.iter().any(|n| n.group_id.is_some());
        let mut ranks = if !has_hints && has_groups {
            try_group_block_ranks(ctx, &acyclic, real_count)
                .unwrap_or_else(|| standard_ranks(self.0, ctx, &acyclic, real_count, has_hints))
        } else {
            standard_ranks(self.0, ctx, &acyclic, real_count, has_hints)
        };
        if !has_hints && has_groups {
            push_external_sinks_past_groups(ctx, &acyclic, &mut ranks);
        }
        build_proper_layered_graph(acyclic, real_count, ranks)
    }
}

/// Place ungrouped pure-sink nodes whose predecessors all belong to a single root
/// group strictly past that group's rightmost layer so they sit cleanly outside
/// the group along the flow axis rather than stacked vertically above/below it.
#[inline(never)]
fn push_external_sinks_past_groups(
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    ranks: &mut [usize],
) {
    let n = ranks.len();
    let gdefs = &ctx.graph.groups;
    let mut has_out = vec![false; n];
    let mut pred_root = vec![u32::MAX; n];
    let mut pred_mixed = vec![false; n];
    for e in &acyclic.edges {
        if e.is_self_loop {
            continue;
        }
        has_out[e.source] = true;
        let Some(gid) = ctx.graph.nodes[e.source].group_id else {
            pred_mixed[e.target] = true;
            continue;
        };
        let root = crate::pipeline::placement::groups::root_group(gdefs, gid);
        if pred_root[e.target] == u32::MAX {
            pred_root[e.target] = root;
        } else if pred_root[e.target] != root {
            pred_mixed[e.target] = true;
        }
    }
    for u in 0..n {
        if ctx.graph.nodes[u].group_id.is_some()
            || has_out[u]
            || pred_mixed[u]
            || pred_root[u] == u32::MAX
        {
            continue;
        }
        let target_root = pred_root[u];
        let mut max_r = 0_usize;
        for (v, node) in ctx.graph.nodes.iter().enumerate() {
            if let Some(gid) = node.group_id {
                if crate::pipeline::placement::groups::root_group(gdefs, gid) == target_root {
                    max_r = max_r.max(ranks[v]);
                }
            }
        }
        if ranks[u] <= max_r {
            ranks[u] = max_r + 1;
        }
    }
}

fn standard_ranks(
    strategy: LayeringStrategy,
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    real_count: usize,
    has_hints: bool,
) -> Vec<usize> {
    let use_simplex = strategy == LayeringStrategy::NetworkSimplex && real_count >= 2 && !has_hints;
    let initial = longest_path_ranks(ctx, acyclic, real_count, !use_simplex);
    if use_simplex {
        run_network_simplex(ctx, acyclic, real_count, initial)
    } else {
        initial
    }
}

/// Partition multi-group graphs into disjoint layer bands per top-level group whenever
/// the contracted group-level dependency graph is acyclic (detected via Bellman–Ford).
#[inline(never)]
fn try_group_block_ranks(
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    n: usize,
) -> Option<Vec<usize>> {
    let gdefs = &ctx.graph.groups;
    let mut keys: Vec<u32> = Vec::new();
    let mut block_of = vec![0_usize; n];
    let mut group_blocks = 0_usize;
    for (u, node) in ctx.graph.nodes.iter().enumerate() {
        let key = node.group_id.map_or(u32::MAX - (u as u32), |gid| {
            crate::pipeline::placement::groups::root_group(gdefs, gid)
        });
        let mut pos = keys.len();
        for (idx, &k) in keys.iter().enumerate() {
            if k == key {
                pos = idx;
                break;
            }
        }
        if pos == keys.len() {
            group_blocks += usize::from(node.group_id.is_some());
            keys.push(key);
        }
        block_of[u] = pos;
    }
    let bcount = keys.len();
    if group_blocks < 2 {
        return None;
    }

    // Intra-block longest-path ranks (DAG relaxation).
    let mut local_rank = vec![0_usize; n];
    for _ in 0..n {
        let mut changed = false;
        for e in &acyclic.edges {
            if !e.is_self_loop && block_of[e.source] == block_of[e.target] {
                let cand = local_rank[e.source] + 1;
                if cand > local_rank[e.target] {
                    local_rank[e.target] = cand;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut span = vec![1_usize; bcount];
    for u in 0..n {
        let b = block_of[u];
        span[b] = span[b].max(local_rank[u] + 1);
    }

    // Inter-block longest-path offsets via Bellman–Ford; update on iteration `bcount` => cycle.
    let mut off = vec![0_usize; bcount];
    for iter in 0..=bcount {
        let mut changed = false;
        for e in &acyclic.edges {
            if !e.is_self_loop {
                let (ba, bb) = (block_of[e.source], block_of[e.target]);
                if ba != bb {
                    let cand = off[ba] + span[ba];
                    if cand > off[bb] {
                        if iter == bcount {
                            return None;
                        }
                        off[bb] = cand;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    for u in 0..n {
        local_rank[u] += off[block_of[u]];
    }

    // Pull net-outflow nodes right within their group's band to shorten cross-group edges.
    for step in 0..n {
        let u = n - 1 - step;
        let b = block_of[u];
        let mut hi = off[b] + span[b] - 1;
        let mut net = 0_i32;
        for e in &acyclic.edges {
            if !e.is_self_loop {
                if e.source == u {
                    hi = hi.min(local_rank[e.target].saturating_sub(1));
                    net += 1;
                } else if e.target == u {
                    net -= 1;
                }
            }
        }
        if net > 0 && hi > local_rank[u] {
            local_rank[u] = hi;
        }
    }

    compact_empty_ranks(&mut local_rank);
    Some(local_rank)
}

impl LayerAssigner for LongestPathLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        StrategyLayerer(LayeringStrategy::LongestPath).assign_layers(ctx, acyclic)
    }
}

impl LayerAssigner for NetworkSimplexLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        StrategyLayerer(LayeringStrategy::NetworkSimplex).assign_layers(ctx, acyclic)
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
    let initial_sources = queue.len();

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
        for &u in &queue[..initial_sources] {
            if ctx.graph.nodes[u].layer_hint.is_none() && out_deg[u] > 0 {
                let mut min_succ = usize::MAX;
                for &v in adj.row(u) {
                    min_succ = min_succ.min(layer_of_node[v]);
                }
                if min_succ != usize::MAX && min_succ > layer_of_node[u] + 1 {
                    layer_of_node[u] = min_succ - 1;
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

    // Compact sparse empty layers (e.g., from large `layer_hint` gaps) while strictly
    // preserving relative layer ordering, preventing empty-bucket and dummy-vertex DoS.
    compact_empty_ranks(&mut layer_of_node);

    layer_of_node
}

/// Remove completely empty layer indices while preserving strict rank ordering.
#[inline(never)]
fn compact_empty_ranks(ranks: &mut [usize]) {
    let max_r = ranks.iter().copied().max().unwrap_or(0);
    if ranks.len() <= 1 || max_r < ranks.len() {
        return;
    }
    let mut present = vec![false; max_r + 1];
    for &r in ranks.iter() {
        present[r] = true;
    }
    let mut map = vec![0_usize; max_r + 1];
    let mut next_id = 0_usize;
    for (r, &used) in present.iter().enumerate() {
        if used {
            map[r] = next_id;
            next_id += 1;
        }
    }
    if next_id <= max_r {
        for r in ranks.iter_mut() {
            *r = map[*r];
        }
    }
}

/// Clean-room Gansner–Koutsofios–North–Vo (1993) Network Simplex solver minimizing
/// $\sum_{(u,v)} w(u,v) \cdot (\text{rank}[v] - \text{rank}[u])$ subject to $\text{rank}[v] - \text{rank}[u] \ge 1$.
fn run_network_simplex(
    ctx: &PipelineContext<'_>,
    acyclic: &AcyclicGraph,
    n: usize,
    initial: Vec<usize>,
) -> Vec<usize> {
    let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(acyclic.edges.len());
    for e in &acyclic.edges {
        if !e.is_self_loop {
            pairs.push((e.source as u32, e.target as u32));
        }
    }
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

    let mut rank: Vec<i32> = Vec::with_capacity(initial.len());
    #[allow(clippy::cast_possible_wrap)]
    for &r in &initial {
        rank.push(r as i32);
    }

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
            add_tree_edge(&mut tree_adj, &mut in_tree, u, v, eidx);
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
    let mut dfs_stack: Vec<usize> = Vec::with_capacity(n * 2);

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
        tree_adj[lu].retain(|&(_, idx)| idx as usize != leave_eidx);
        tree_adj[lv].retain(|&(_, idx)| idx as usize != leave_eidx);
        add_tree_edge(&mut tree_adj, &mut in_tree, nu, nv, enter_eidx);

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
    let mut min_r = i32::MAX;
    for &r in &rank {
        if r < min_r {
            min_r = r;
        }
    }
    if min_r == i32::MAX {
        min_r = 0;
    }
    let mut out: Vec<usize> = Vec::with_capacity(rank.len());
    for &r in &rank {
        out.push((r - min_r) as usize);
    }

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
                add_tree_edge(tree_adj, in_tree, u, other, eidx);
                queue.push(other);
            } else {
                frontier.push(eidx);
            }
        }
    }
}

#[inline(never)]
fn add_tree_edge(
    tree_adj: &mut [Vec<(u32, u32)>],
    in_tree: &mut [bool],
    u: usize,
    v: usize,
    eidx: usize,
) {
    in_tree[eidx] = true;
    tree_adj[u].push((v as u32, eidx as u32));
    tree_adj[v].push((u as u32, eidx as u32));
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
    stack: &mut Vec<usize>,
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
        stack.push(root << 1);
        while let Some(packed) = stack.pop() {
            let u = packed >> 1;
            if (packed & 1) != 0 {
                lim[u] = timer;
                timer += 1;
                postorder.push(u);
                if parent_edge[u] != usize::MAX {
                    edge_child[parent_edge[u]] = u;
                }
            } else {
                low[u] = timer;
                stack.push((u << 1) | 1);
                for &(nbr, eidx) in &tree_adj[u] {
                    let nbr = nbr as usize;
                    if !visited[nbr] {
                        visited[nbr] = true;
                        parent[nbr] = u;
                        parent_edge[nbr] = eidx as usize;
                        stack.push(nbr << 1);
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

/// A greedy order can reverse an edge even in a DAG. Restore the input direction
/// only when a topological traversal confirms that no feedback edge is needed.
pub(super) fn orient_as_dag(mut g: AcyclicGraph, n: usize) -> Option<AcyclicGraph> {
    let mut indegree = vec![0usize; n];
    for e in &mut g.edges {
        if e.reversed {
            core::mem::swap(&mut e.source, &mut e.target);
            e.reversed = false;
        }
        indegree[e.target] += 1;
    }
    let mut queue: Vec<_> = (0..n).filter(|&u| indegree[u] == 0).collect();
    let mut pos = 0;
    while pos < queue.len() {
        let u = queue[pos];
        pos += 1;
        for e in &g.edges {
            if e.source == u {
                indegree[e.target] -= 1;
                if indegree[e.target] == 0 {
                    queue.push(e.target);
                }
            }
        }
    }
    g.reversed_count = 0;
    (pos == n).then_some(g)
}

/// Insert dummy waypoints for each edge spanning more than one rank.
pub(super) fn build_proper_layered_graph(
    acyclic: AcyclicGraph,
    real_node_count: usize,
    mut layer_of_node: Vec<usize>,
) -> LayeredGraph {
    const MAX_DUMMY_VERTICES: usize = 65_536;

    let layer_count = layer_of_node.iter().copied().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); layer_count];
    for (node_idx, &layer_idx) in layer_of_node.iter().enumerate() {
        layers[layer_idx].push(node_idx);
    }

    let edge_count = acyclic.edges.len();
    let mut segment_edges = Vec::with_capacity(edge_count);
    let mut edge_chains: Vec<Vec<usize>> = vec![Vec::new(); edge_count];
    let mut dummy_budget = MAX_DUMMY_VERTICES;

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
        let needed = span - 1;
        if needed > dummy_budget {
            continue;
        }
        dummy_budget -= needed;
        let mut chain = Vec::with_capacity(needed);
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

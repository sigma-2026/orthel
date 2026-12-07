//! Stage 2: Clean-room proper topological layer assignment with dummy-node chains.
//!
//! Based on Sugiyama, Tagawa, & Toda (1981):
//! 1. Computes longest-path topological layers (with `layer_hint` and Mental-Map seeding).
//! 2. Pulls unconstrained source nodes forward to minimize unnecessary edge span.
//! 3. Splits long edges (`layer[target] - layer[source] > 1`) into 1-layer proper
//!    `SegmentEdge` chains via virtual dummy waypoints so downstream crossing minimization,
//!    Brandes–Köpf placement, and orthogonal routing keep long edges away from intermediate nodes.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use super::ir::{AcyclicGraph, LayeredGraph, PipelineContext, SegmentEdge};
use super::traits::LayerAssigner;

/// Default Stage 2 strategy: Kahn longest-path layering + source span tightening
/// + Sugiyama proper dummy-vertex chain insertion.
#[derive(Debug, Clone, Copy, Default)]
pub struct LongestPathLayerer;

impl LayerAssigner for LongestPathLayerer {
    fn assign_layers(&self, ctx: &PipelineContext<'_>, acyclic: AcyclicGraph) -> LayeredGraph {
        let real_count = ctx.graph.nodes.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); real_count];
        let mut in_deg = vec![0_usize; real_count];

        for e in &acyclic.edges {
            if e.is_self_loop {
                continue;
            }
            adj[e.source].push(e.target);
            in_deg[e.target] += 1;
        }

        let mut layer_of_node = vec![0_usize; real_count];
        let mut queue = VecDeque::new();
        let initial_in_deg = in_deg.clone();

        for (u, node) in ctx.graph.nodes.iter().enumerate() {
            if let Some(hint) = node.layer_hint {
                layer_of_node[u] = hint as usize;
            } else if ctx.options.stability_weight > 0.0 && in_deg[u] == 0 && adj[u].is_empty() {
                if let Some(prev) = ctx.mental_map.get(node.id) {
                    layer_of_node[u] = prev.layer as usize;
                }
            }
            if in_deg[u] == 0 {
                queue.push_back(u);
            }
        }

        while let Some(u) = queue.pop_front() {
            let next_layer = layer_of_node[u] + 1;
            for &v in &adj[u] {
                if next_layer > layer_of_node[v] {
                    layer_of_node[v] = next_layer;
                }
                in_deg[v] -= 1;
                if in_deg[v] == 0 {
                    queue.push_back(v);
                }
            }
        }

        // Tighten unconstrained source nodes toward their earliest successor to reduce long spans.
        for (u, node) in ctx.graph.nodes.iter().enumerate() {
            if node.layer_hint.is_none() && initial_in_deg[u] == 0 && !adj[u].is_empty() {
                if let Some(min_succ_layer) = adj[u].iter().map(|&v| layer_of_node[v]).min() {
                    if min_succ_layer > layer_of_node[u] + 1 {
                        layer_of_node[u] = min_succ_layer - 1;
                    }
                }
            }
        }

        // Compact leading empty layers while preserving relative offsets.
        if let Some(&min_layer) = layer_of_node.iter().min() {
            if min_layer > 0 {
                for layer in &mut layer_of_node {
                    *layer -= min_layer;
                }
            }
        }

        build_proper_layered_graph(acyclic, real_count, layer_of_node)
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
        // 0 -> 1 -> 2 -> 3 plus long shortcut 0 -> 3 (span 3 -> 2 dummies, 1 inner segment)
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
        assert_eq!(
            layered
                .segment_edges
                .iter()
                .filter(|s| s.is_inner_segment)
                .count(),
            1
        );
        for seg in &layered.segment_edges {
            assert_eq!(
                layered.layer_of_node[seg.target],
                layered.layer_of_node[seg.source] + 1
            );
        }
    }
}

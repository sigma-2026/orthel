//! Bounded, deterministic refinement of ordinary DAGs. Evaluate the routed drawing:
//! crossings of layer edges alone cannot see detours, bends or excess whitespace.
use super::{
    components, crossing, finalize_single_component, layering, placement,
    BarycenterCrossingMinimizer, ChannelOrthogonalRouter, CoordinateAssigner, CrossingMinimizer,
    CycleBreaker, DefaultPipeline, EdgeRouter, GreedyFasCycleBreaker, LayerAssigner, LayeredGraph,
    OrderedGraph, PipelineContext,
};
use crate::index::MentalMapIndex;
use crate::model::{
    validate, Graph, LayeringStrategy, LayoutOptions, LayoutResult, PlacementStrategy,
};
use crate::OrthelError;
use alloc::{vec, vec::Vec};

pub(crate) fn layout_layered(
    graph: &Graph,
    options: &LayoutOptions,
) -> Result<LayoutResult, OrthelError> {
    validate::validate(graph, options)?;
    if graph.nodes.is_empty() {
        return Ok(LayoutResult::default());
    }
    let parts = components::partition_components(graph);
    Ok(if parts.len() > 1 {
        components::run_decomposed(graph, options, &parts, component)
    } else {
        component(graph, options)
    })
}

fn component(g: &Graph, o: &LayoutOptions) -> LayoutResult {
    let pipeline = DefaultPipeline::standard()
        .with_layer_assigner(layering::StrategyLayerer(o.layering_strategy))
        .with_coordinate_assigner(placement::StrategyPlacer(o.placement_strategy));
    let n = g.nodes.len();
    if !(4..=160).contains(&n)
        || g.edges.len() < n
        || g.edges.len() > 240
        || o.crossing_sweeps < 4
        || o.preserve_model_order
        || !g.ports.is_empty()
        || !g.groups.is_empty()
        || o.placement_strategy != PlacementStrategy::Balanced
        || o.layering_strategy != LayeringStrategy::NetworkSimplex
        || g.nodes
            .iter()
            .any(|x| x.layer_hint.is_some() || x.group_id.is_some())
        || g.edges
            .iter()
            .any(|x| x.source_node == x.target_node || x.label_width > 0. || x.label_height > 0.)
        || g.previous_layout
            .as_ref()
            .is_some_and(|p| p.nodes.len() != n)
    {
        return pipeline.run_single_component(g, o);
    }
    let empty = MentalMapIndex::default();
    let ctx = PipelineContext {
        graph: g,
        options: o,
        mental_map: &empty,
    };
    let acyclic = GreedyFasCycleBreaker.break_cycles(&ctx);
    let acyclic = if acyclic.reversed_count != 0 {
        let Some(dag) = layering::orient_as_dag(acyclic, n) else {
            return pipeline.run_single_component(g, o);
        };
        dag
    } else {
        acyclic
    };
    let layered = layering::StrategyLayerer(o.layering_strategy).assign_layers(&ctx, acyclic);
    if layered.total_node_count > 450 {
        return pipeline.run_single_component(g, o);
    }
    let early = layering::StrategyLayerer(LayeringStrategy::LongestPath)
        .assign_layers(&ctx, layered.acyclic.clone());
    let mut tried = vec![layered.layer_of_node[..n].to_vec()];
    let scheduled = schedule(&ctx, &layered, false);
    let from_sinks = schedule(&ctx, &layered, true);
    let ranked = redistribute(&ctx, &layered);

    let ordered = BarycenterCrossingMinimizer.minimize_crossings(&ctx, layered);
    let mut result = draw(&ctx, ordered.clone(), false);
    let base = measure(&result, o);
    let mut best = base;
    let mut chosen = ordered.clone();
    let mut consider = |ord: &OrderedGraph, band: bool| {
        let candidate = draw(&ctx, ord.clone(), band);
        let m = measure(&candidate, o);
        if m.cross <= base.cross
            && m.span <= base.span + 0.001
            && m.length <= base.length * 1.25
            && m.bends <= base.bends * 1.5 + 2.
            && m.cost(base) < best.cost(base)
        {
            result = candidate;
            best = m;
            true
        } else {
            false
        }
    };
    consider(&ordered, true);
    for alt in [ranked, scheduled, from_sinks, Some(early)]
        .into_iter()
        .flatten()
    {
        if alt.total_node_count > 450 || tried.iter().any(|r| r[..] == alt.layer_of_node[..n]) {
            continue;
        }
        tried.push(alt.layer_of_node[..n].to_vec());
        let order = BarycenterCrossingMinimizer.minimize_crossings(&ctx, alt);
        let aligned = consider(&order, false);
        if consider(&order, true) || aligned {
            chosen = order;
        }
    }
    let refined = crossing::branch_order(&ctx, chosen.clone());
    let aligned = consider(&refined, false);
    if consider(&refined, true) || aligned {
        chosen = refined;
    }
    let old = best;
    let placed = placement::trunk_placement(&ctx, chosen);
    let routes = ChannelOrthogonalRouter.route_edges(&ctx, &placed);
    let mut other = finalize_single_component(g, o, ctx.mental_map, placed, routes);
    let m = measure(&other, o);
    super::straighten::reduce(g, o, &mut result);
    if m.cross <= old.cross && m.span <= old.span + 0.001 && m.bends <= old.bends + 8. {
        super::straighten::reduce(g, o, &mut other);
        let m = measure(&other, o);
        let incumbent = measure(&result, o);
        if m.cross <= incumbent.cross
            && m.span <= incumbent.span + 0.001
            && m.bends < incumbent.bends
            && m.length <= incumbent.length
            && super::straighten::no_more_crowded(&other, &result, o.edge_spacing)
        {
            result = other;
        }
    }
    if g.previous_layout.is_some() {
        let history = MentalMapIndex::from_graph(g);
        // Replay exactly when this is the same drawing. On an actual edit, the
        // existing stability-aware pipeline must take precedence over a fresh layout.
        if !result.nodes.iter().all(|n| {
            history.get(n.id).is_some_and(|p| {
                p.x.to_bits() == n.x.to_bits()
                    && p.y.to_bits() == n.y.to_bits()
                    && p.layer == n.layer
                    && p.order == n.order
            })
        }) {
            return pipeline.run_single_component(g, o);
        }
    }
    result
}

fn draw(ctx: &PipelineContext<'_>, ordered: OrderedGraph, band: bool) -> LayoutResult {
    let placed = if band {
        placement::band_placement(ctx, ordered)
    } else {
        placement::StrategyPlacer(PlacementStrategy::Balanced).assign_coordinates(ctx, ordered)
    };
    let routes = ChannelOrthogonalRouter.route_edges(ctx, &placed);
    finalize_single_component(ctx.graph, ctx.options, ctx.mental_map, placed, routes)
}

/// Draw long branches on a shared wavefront instead of filling one rank with
/// every ready leaf. Critical-path priority keeps the number of ranks bounded.
fn schedule(ctx: &PipelineContext<'_>, g: &LayeredGraph, from_sinks: bool) -> Option<LayeredGraph> {
    let n = g.real_node_count;
    let mut succ = vec![Vec::new(); n];
    let mut indeg = vec![0; n];
    for e in &g.acyclic.edges {
        let (src, tgt) = if from_sinks {
            (e.target, e.source)
        } else {
            (e.source, e.target)
        };
        succ[src].push(tgt);
        indeg[tgt] += 1;
    }
    let mut path = vec![1; n];
    for k in 0..g.layers.len() {
        let row = &g.layers[if from_sinks {
            k
        } else {
            g.layers.len() - k - 1
        }];
        for &u in row {
            if u < n {
                for &v in &succ[u] {
                    path[u] = path[u].max(1 + path[v]);
                }
            }
        }
    }
    let mut sz = Vec::new();
    for node in &ctx.graph.nodes {
        sz.push(
            (if ctx.options.direction.is_horizontal() {
                node.height
            } else {
                node.width
            }) + ctx.options.node_spacing,
        );
    }
    let budget = sz.iter().sum::<f32>() / (g.layer_count() as f32) * 1.35;
    let mut ready: Vec<_> = (0..n).filter(|&u| indeg[u] == 0).collect();
    let mut ranks = vec![0; n];
    let mut rank = 0;
    while !ready.is_empty() {
        crate::index::sort::sort_usize_by(&mut ready, &mut |a, b| {
            path[b].cmp(&path[a]).then_with(|| a.cmp(&b))
        });
        let mut later = Vec::new();
        let mut sum = 0.;
        for &u in &ready {
            if sum > 0. && sz[u] + sum > budget {
                later.push(u);
                continue;
            }
            sum += sz[u];
            ranks[u] = rank;
            for &v in &succ[u] {
                indeg[v] -= 1;
                if indeg[v] == 0 {
                    later.push(v);
                }
            }
        }
        rank += 1;
        ready = later;
    }
    if rank > g.layer_count() + g.layer_count().div_ceil(2) {
        return None;
    }
    if from_sinks {
        for level in &mut ranks {
            *level = rank - 1 - *level;
        }
    }
    let expanded = n + g
        .acyclic
        .edges
        .iter()
        .map(|e| ranks[e.target] - ranks[e.source] - 1)
        .sum::<usize>();
    (expanded <= 450).then(|| layering::build_proper_layered_graph(g.acyclic.clone(), n, ranks))
}

/// Shift only within predecessor/successor bounds. Layer loads count physical
/// node widths, not vertex counts. Penalize extra virtual corridors on long edges.
fn redistribute(ctx: &PipelineContext<'_>, layered: &LayeredGraph) -> Option<LayeredGraph> {
    let n = layered.real_node_count;
    let mut ranks = layered.layer_of_node[..n].to_vec();
    let mut loads = vec![0.; layered.layer_count()];
    let horizontal = ctx.options.direction.is_horizontal();
    let sizes: Vec<_> = ctx
        .graph
        .nodes
        .iter()
        .map(|n| if horizontal { n.height } else { n.width })
        .collect();
    for (i, &r) in ranks.iter().enumerate() {
        loads[r] += sizes[i] + ctx.options.node_spacing;
    }
    let mut changed = false;
    for sweep in 0..3 {
        for i in 0..n {
            let u = if sweep % 2 == 0 { n - i - 1 } else { i };
            let cur = ranks[u];
            let (mut lo, mut hi, mut net) = (0, loads.len() - 1, 0i32);
            for e in &layered.acyclic.edges {
                if e.target == u {
                    lo = lo.max(ranks[e.source] + 1);
                    net += 1;
                }
                if e.source == u {
                    hi = hi.min(ranks[e.target] - 1);
                    net -= 1;
                }
            }
            let size = sizes[u] + ctx.options.node_spacing;
            let mut best = cur;
            let mut cost = loads[cur] - size;
            for (l, &load) in loads.iter().enumerate().take(hi + 1).skip(lo) {
                let distance = l as f32 - cur as f32;
                let c = load
                    + (net as f32 * distance) * ctx.options.node_spacing
                    + distance.abs() * ctx.options.edge_spacing;
                if l != cur && c + 1. < cost {
                    best = l;
                    cost = c;
                }
            }
            if best != cur {
                loads[cur] -= size;
                loads[best] += size;
                ranks[u] = best;
                changed = true;
            }
        }
    }
    if !changed {
        return None;
    }
    let expanded = n + layered
        .acyclic
        .edges
        .iter()
        .map(|e| ranks[e.target] - ranks[e.source] - 1)
        .sum::<usize>();
    (expanded <= 450)
        .then(|| layering::build_proper_layered_graph(layered.acyclic.clone(), n, ranks))
}

#[derive(Clone, Copy)]
struct Measure {
    cross: u32,
    span: f32,
    length: f32,
    bends: f32,
}
impl Measure {
    fn cost(self, base: Self) -> f32 {
        6. * self.cross as f32 / (base.cross + 1) as f32
            + 2. * self.span / base.span.max(1.)
            + 0.65 * self.bends / base.bends.max(1.)
            + 0.5 * self.length / base.length.max(1.)
    }
}
fn measure(result: &LayoutResult, options: &LayoutOptions) -> Measure {
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for n in &result.nodes {
        let (start, size) = if options.direction.is_horizontal() {
            (n.y, n.height)
        } else {
            (n.x, n.width)
        };
        mn = mn.min(start);
        mx = mx.max(start + size);
    }
    let (mut horizontals, mut verticals) = (Vec::new(), Vec::new());
    let mut m = Measure {
        cross: 0,
        span: mx - mn,
        length: 0.,
        bends: 0.,
    };
    for (idx, e) in result.edges.iter().enumerate() {
        let mut prev = None;
        for pair in e.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let flat = (a.y - b.y).abs() < f32::EPSILON;
            if prev.is_some_and(|p| p != flat) {
                m.bends += 1.;
            }
            prev = Some(flat);
            let (set, along, low, high) = if flat {
                (&mut horizontals, a.y, a.x.min(b.x), a.x.max(b.x))
            } else {
                (&mut verticals, a.x, a.y.min(b.y), a.y.max(b.y))
            };
            set.push((along, low, high, idx));
            m.length += high - low;
        }
    }
    for &(y, x0, x1, e) in &horizontals {
        for &(x, y0, y1, f) in &verticals {
            if e != f && x > x0 + 0.001 && x < x1 - 0.001 && y > y0 + 0.001 && y < y1 - 0.001 {
                m.cross += 1;
            }
        }
    }
    m
}

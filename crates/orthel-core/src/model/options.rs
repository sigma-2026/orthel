//! Global layout configuration options.

use crate::geom::Direction;

/// Maximum permitted `crossing_sweeps` accepted by [`crate::layout`] validation.
///
/// Caps Stage 3 barycenter sweeps to prevent CPU spin denial-of-service from untrusted or
/// malformed binary `OTHL` v1 headers while remaining far above practical values.
pub const MAX_CROSSING_SWEEPS: u32 = 256;

/// High-level layout algorithm selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LayoutAlgorithm {
    /// Clean-room 5-stage orthogonal layered layout (default).
    #[default]
    Layered = 0,
    /// Linear-time tidy orthogonal tree layout (Reingold–Tilford / Buchheim 2002).
    Tree = 1,
    /// Damped Fruchterman–Reingold force-directed layout with overlap removal and orthogonal routing.
    Force = 2,
}

/// Stage 2 layer assignment strategy (used when `algorithm == LayoutAlgorithm::Layered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LayeringStrategy {
    /// Optimal total edge-span minimization via Network Simplex (Gansner et al. 1993) — default.
    #[default]
    NetworkSimplex = 0,
    /// Fast Kahn longest-path layering with source span tightening.
    LongestPath = 1,
}

/// Stage 4 coordinate assignment strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum PlacementStrategy {
    /// Brandes–Köpf (2001) balanced 4-alignment coordinate assignment (default).
    #[default]
    Balanced = 0,
    /// Centered layered placement, or width-aware sibling reordering for an unconstrained tree.
    Compact = 1,
}

/// Global layout configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutOptions {
    /// Primary flow direction.
    pub direction: Direction,
    /// Minimum gap between adjacent nodes within the same layer.
    pub node_spacing: f32,
    /// Minimum gap between consecutive layers (orthogonal routing channel width).
    pub layer_spacing: f32,
    /// Minimum gap between parallel orthogonal edge segments inside a channel.
    pub edge_spacing: f32,
    /// Outer padding around the final graph bounding box.
    pub padding: f32,
    /// Padding around lightweight group bounding boxes.
    pub group_padding: f32,
    /// Optional independent top padding for group containers (e.g. header bar clearance).
    /// `0.0` falls back to `group_padding`.
    pub group_padding_top: f32,
    /// Optional target `width / height` aspect ratio for 2D disconnected-component packing.
    /// `0.0` preserves classic 1D secondary-axis stacking.
    pub aspect_ratio: f32,
    /// When `true`, preserve the input node declaration order within every layer during crossing minimization.
    pub preserve_model_order: bool,
    /// Mental-Map stability weight in `[0.0, 1.0]`.
    /// `0.0` = pure fresh optimization; `1.0` = maximum preservation of prior relative ordering.
    pub stability_weight: f32,
    /// Number of forward/backward crossing-minimization sweeps.
    pub crossing_sweeps: u32,
    /// Coordinate assignment strategy used by [`crate::layout`].
    pub placement_strategy: PlacementStrategy,
    /// Layer assignment strategy used by [`crate::layout`] in layered mode.
    pub layering_strategy: LayeringStrategy,
    /// High-level layout algorithm used by [`crate::layout`].
    pub algorithm: LayoutAlgorithm,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            direction: Direction::Right,
            node_spacing: 32.0,
            layer_spacing: 64.0,
            edge_spacing: 12.0,
            padding: 24.0,
            group_padding: 20.0,
            group_padding_top: 0.0,
            aspect_ratio: 0.0,
            preserve_model_order: false,
            stability_weight: 0.65,
            crossing_sweeps: 8,
            placement_strategy: PlacementStrategy::Balanced,
            layering_strategy: LayeringStrategy::NetworkSimplex,
            algorithm: LayoutAlgorithm::Layered,
        }
    }
}

impl LayoutOptions {
    /// Set the primary flow direction.
    #[must_use]
    pub const fn with_direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    /// Set `(node_spacing, layer_spacing, edge_spacing)`.
    #[must_use]
    pub const fn with_spacing(
        mut self,
        node_spacing: f32,
        layer_spacing: f32,
        edge_spacing: f32,
    ) -> Self {
        self.node_spacing = node_spacing;
        self.layer_spacing = layer_spacing;
        self.edge_spacing = edge_spacing;
        self
    }

    /// Set outer canvas padding and group bounding-box padding.
    #[must_use]
    pub const fn with_padding(mut self, padding: f32, group_padding: f32) -> Self {
        self.padding = padding;
        self.group_padding = group_padding;
        self
    }

    /// Set Mental-Map stability weight in `[0.0, 1.0]`.
    #[must_use]
    pub const fn with_stability(mut self, stability_weight: f32) -> Self {
        self.stability_weight = stability_weight;
        self
    }

    /// Set the coordinate placement strategy (`Balanced` vs `Compact`).
    #[must_use]
    pub const fn with_placement_strategy(mut self, strategy: PlacementStrategy) -> Self {
        self.placement_strategy = strategy;
        self
    }

    /// Set the Stage 2 layering strategy (`NetworkSimplex` vs `LongestPath`).
    #[must_use]
    pub const fn with_layering_strategy(mut self, strategy: LayeringStrategy) -> Self {
        self.layering_strategy = strategy;
        self
    }

    /// Set the high-level layout algorithm (`Layered`, `Tree`, or `Force`).
    #[must_use]
    pub const fn with_algorithm(mut self, algorithm: LayoutAlgorithm) -> Self {
        self.algorithm = algorithm;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_documented_contract() {
        let d = LayoutOptions::default();
        assert_eq!(d.direction, Direction::Right);
        assert!((d.node_spacing - 32.0).abs() < 1e-6);
        assert!((d.layer_spacing - 64.0).abs() < 1e-6);
        assert!((d.edge_spacing - 12.0).abs() < 1e-6);
        assert!((d.padding - 24.0).abs() < 1e-6);
        assert!((d.group_padding - 20.0).abs() < 1e-6);
        assert!((d.group_padding_top - 0.0).abs() < 1e-6);
        assert!((d.aspect_ratio - 0.0).abs() < 1e-6);
        assert!(!d.preserve_model_order);
        assert!((d.stability_weight - 0.65).abs() < 1e-6);
        assert_eq!(d.crossing_sweeps, 8);
        assert_eq!(d.placement_strategy, PlacementStrategy::Balanced);
        assert_eq!(d.layering_strategy, LayeringStrategy::NetworkSimplex);
        assert_eq!(d.algorithm, LayoutAlgorithm::Layered);
    }

    #[test]
    fn each_builder_sets_only_its_own_fields() {
        let base = LayoutOptions::default();

        let d = base.clone().with_direction(Direction::Up);
        assert_eq!(d.direction, Direction::Up);
        assert!((d.node_spacing - base.node_spacing).abs() < 1e-6);

        let s = base.clone().with_spacing(10.0, 20.0, 30.0);
        assert!((s.node_spacing - 10.0).abs() < 1e-6);
        assert!((s.layer_spacing - 20.0).abs() < 1e-6);
        assert!((s.edge_spacing - 30.0).abs() < 1e-6);
        assert!((s.padding - base.padding).abs() < 1e-6);

        let p = base.clone().with_padding(5.0, 6.0);
        assert!((p.padding - 5.0).abs() < 1e-6);
        assert!((p.group_padding - 6.0).abs() < 1e-6);
        assert!((p.layer_spacing - base.layer_spacing).abs() < 1e-6);

        let st = base.clone().with_stability(0.25);
        assert!((st.stability_weight - 0.25).abs() < 1e-6);
        assert_eq!(st.direction, base.direction);

        let ps = base
            .clone()
            .with_placement_strategy(PlacementStrategy::Compact);
        assert_eq!(ps.placement_strategy, PlacementStrategy::Compact);
        assert_eq!(ps.layering_strategy, base.layering_strategy);

        let ls = base
            .clone()
            .with_layering_strategy(LayeringStrategy::LongestPath);
        assert_eq!(ls.layering_strategy, LayeringStrategy::LongestPath);
        assert_eq!(ls.placement_strategy, base.placement_strategy);

        let al = base.clone().with_algorithm(LayoutAlgorithm::Force);
        assert_eq!(al.algorithm, LayoutAlgorithm::Force);
        assert_eq!(al.layering_strategy, base.layering_strategy);
    }

    #[test]
    fn builders_compose_in_a_single_chain() {
        let composed = LayoutOptions::default()
            .with_direction(Direction::Down)
            .with_spacing(8.0, 16.0, 4.0)
            .with_padding(2.0, 3.0)
            .with_stability(1.0)
            .with_placement_strategy(PlacementStrategy::Compact)
            .with_layering_strategy(LayeringStrategy::LongestPath)
            .with_algorithm(LayoutAlgorithm::Tree);

        assert_eq!(composed.direction, Direction::Down);
        assert!((composed.node_spacing - 8.0).abs() < 1e-6);
        assert!((composed.layer_spacing - 16.0).abs() < 1e-6);
        assert!((composed.edge_spacing - 4.0).abs() < 1e-6);
        assert!((composed.padding - 2.0).abs() < 1e-6);
        assert!((composed.group_padding - 3.0).abs() < 1e-6);
        assert!((composed.stability_weight - 1.0).abs() < 1e-6);
        assert_eq!(composed.placement_strategy, PlacementStrategy::Compact);
        assert_eq!(composed.layering_strategy, LayeringStrategy::LongestPath);
        assert_eq!(composed.algorithm, LayoutAlgorithm::Tree);
    }

    #[test]
    fn algorithm_and_strategy_discriminants_are_stable_for_the_wire_format() {
        // These values are written verbatim into OTHL v1 flags, so they must never drift.
        assert_eq!(LayoutAlgorithm::Layered as u8, 0);
        assert_eq!(LayoutAlgorithm::Tree as u8, 1);
        assert_eq!(LayoutAlgorithm::Force as u8, 2);
        assert_eq!(LayeringStrategy::NetworkSimplex as u8, 0);
        assert_eq!(LayeringStrategy::LongestPath as u8, 1);
        assert_eq!(PlacementStrategy::Balanced as u8, 0);
        assert_eq!(PlacementStrategy::Compact as u8, 1);
    }
}

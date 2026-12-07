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
    /// Fast centered layer-aligned placement (`CompactAlignedPlacer`).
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

//! Global layout configuration options.

use crate::geom::Direction;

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
}

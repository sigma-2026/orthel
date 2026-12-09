//! Input graph topology primitives: `Graph`, `Node`, `Port`, and `Edge`.

use alloc::vec::Vec;

use super::PreviousLayout;

/// Side of a node boundary where a port attaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum PortSide {
    /// Engine automatically chooses the natural side from flow direction.
    #[default]
    Auto = 0,
    /// Top boundary (`y = node.y`).
    North = 1,
    /// Right boundary (`x = node.x + node.width`).
    East = 2,
    /// Bottom boundary (`y = node.y + node.height`).
    South = 3,
    /// Left boundary (`x = node.x`).
    West = 4,
}

impl PortSide {
    /// Decode from a raw ABI discriminant byte.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Auto),
            1 => Some(Self::North),
            2 => Some(Self::East),
            3 => Some(Self::South),
            4 => Some(Self::West),
            _ => None,
        }
    }
}

/// Constraint governing how ports may be arranged along node boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum PortConstraint {
    /// Ports may be placed freely on any side.
    Free = 0,
    /// Port side is fixed; relative order along the side may be optimized.
    FixedSide = 1,
    /// Both port side and relative order along the side are preserved.
    #[default]
    FixedOrder = 2,
    /// Exact `(offset_x, offset_y)` coordinates relative to the node are preserved.
    FixedPosition = 3,
    /// Port side is fixed and position along the side uses normalized `[0.0, 1.0]` ratio from `offset_x`/`offset_y`.
    FixedRatio = 4,
}

impl PortConstraint {
    /// Decode from a raw ABI discriminant byte.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Free),
            1 => Some(Self::FixedSide),
            2 => Some(Self::FixedOrder),
            3 => Some(Self::FixedPosition),
            4 => Some(Self::FixedRatio),
            _ => None,
        }
    }
}

/// Preferred anchor position for an edge label along its routed polyline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LabelPlacement {
    /// Anchor near the middle of the longest orthogonal segment (default).
    #[default]
    Center = 0,
    /// Anchor near the target (head) end of the edge.
    Head = 1,
    /// Anchor near the source (tail) end of the edge.
    Tail = 2,
}

impl LabelPlacement {
    /// Decode from a raw ABI discriminant byte.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Center),
            1 => Some(Self::Head),
            2 => Some(Self::Tail),
            _ => None,
        }
    }
}

/// A rectangular node in the input graph.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Stable user-assigned identifier (dense indices `0..n` are recommended).
    pub id: u32,
    /// Node width in pixels/units.
    pub width: f32,
    /// Node height in pixels/units.
    pub height: f32,
    /// Optional lightweight group/cluster identifier (`None` if ungrouped).
    pub group_id: Option<u32>,
    /// Port arrangement constraint for this node.
    pub port_constraint: PortConstraint,
    /// Optional explicit layer hint (`None` for automatic layering).
    pub layer_hint: Option<u32>,
}

impl Node {
    /// Create a standard ungrouped node with `FixedOrder` port constraints.
    #[must_use]
    pub const fn new(id: u32, width: f32, height: f32) -> Self {
        Self {
            id,
            width,
            height,
            group_id: None,
            port_constraint: PortConstraint::FixedOrder,
            layer_hint: None,
        }
    }

    /// Assign this node to a lightweight group container.
    #[must_use]
    pub const fn with_group(mut self, group_id: u32) -> Self {
        self.group_id = Some(group_id);
        self
    }

    /// Set an explicit topological layer hint.
    #[must_use]
    pub const fn with_layer_hint(mut self, layer: u32) -> Self {
        self.layer_hint = Some(layer);
        self
    }

    /// Set the port arrangement constraint for this node.
    #[must_use]
    pub const fn with_port_constraint(mut self, constraint: PortConstraint) -> Self {
        self.port_constraint = constraint;
        self
    }
}

/// A connection port attached to a node.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    /// Port identifier.
    pub id: u32,
    /// Owning node index (index into `Graph::nodes`).
    pub node_index: u32,
    /// Preferred or fixed side on the owning node.
    pub side: PortSide,
    /// Explicit order index along the side (lower comes first).
    pub order: u32,
    /// Optional explicit relative X offset (used when `PortConstraint::FixedPosition`).
    pub offset_x: f32,
    /// Optional explicit relative Y offset (used when `PortConstraint::FixedPosition`).
    pub offset_y: f32,
}

impl Port {
    /// Create a port on a specific side with a given order.
    #[must_use]
    pub const fn new(id: u32, node_index: u32, side: PortSide, order: u32) -> Self {
        Self {
            id,
            node_index,
            side,
            order,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }

    /// Attach explicit `(offset_x, offset_y)` coordinates (used with `PortConstraint::FixedPosition`).
    #[must_use]
    pub const fn with_offset(mut self, offset_x: f32, offset_y: f32) -> Self {
        self.offset_x = offset_x;
        self.offset_y = offset_y;
        self
    }
}

/// Optional hierarchy descriptor for a compound group container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    /// Group identifier referenced by [`Node::group_id`] or child [`Group::parent_group`].
    pub id: u32,
    /// Optional enclosing parent group identifier (`None` for top-level groups).
    pub parent_group: Option<u32>,
}

impl Group {
    /// Create a top-level group descriptor.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self {
            id,
            parent_group: None,
        }
    }

    /// Create a nested group descriptor enclosed by `parent_group`.
    #[must_use]
    pub const fn with_parent(id: u32, parent_group: u32) -> Self {
        Self {
            id,
            parent_group: Some(parent_group),
        }
    }
}

/// A directed edge connecting two nodes (optionally via explicit ports and label box).
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Edge identifier.
    pub id: u32,
    /// Source node index (index into `Graph::nodes`).
    pub source_node: u32,
    /// Optional source port index (index into `Graph::ports`).
    pub source_port: Option<u32>,
    /// Target node index (index into `Graph::nodes`).
    pub target_node: u32,
    /// Optional target port index (index into `Graph::ports`).
    pub target_port: Option<u32>,
    /// Optional edge label width (`0.0` when unlabeled).
    pub label_width: f32,
    /// Optional edge label height (`0.0` when unlabeled).
    pub label_height: f32,
    /// Preferred edge label anchor position along the routed polyline.
    pub label_placement: LabelPlacement,
}

impl Edge {
    /// Create a node-to-node directed edge without explicit ports.
    #[must_use]
    pub const fn new(id: u32, source_node: u32, target_node: u32) -> Self {
        Self {
            id,
            source_node,
            source_port: None,
            target_node,
            target_port: None,
            label_width: 0.0,
            label_height: 0.0,
            label_placement: LabelPlacement::Center,
        }
    }

    /// Create a port-to-port directed edge.
    #[must_use]
    pub const fn with_ports(
        id: u32,
        source_node: u32,
        source_port: u32,
        target_node: u32,
        target_port: u32,
    ) -> Self {
        Self {
            id,
            source_node,
            source_port: Some(source_port),
            target_node,
            target_port: Some(target_port),
            label_width: 0.0,
            label_height: 0.0,
            label_placement: LabelPlacement::Center,
        }
    }

    /// Attach a rectangular label box `(width, height)` for automatic obstacle-avoiding placement.
    #[must_use]
    pub const fn with_label(mut self, width: f32, height: f32) -> Self {
        self.label_width = width;
        self.label_height = height;
        self
    }

    /// Set the preferred edge label anchor position (`Center`, `Head`, or `Tail`).
    #[must_use]
    pub const fn with_label_placement(mut self, placement: LabelPlacement) -> Self {
        self.label_placement = placement;
        self
    }
}

/// Input graph passed to [`crate::layout`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Graph {
    /// Nodes in the graph.
    pub nodes: Vec<Node>,
    /// Ports attached to nodes.
    pub ports: Vec<Port>,
    /// Directed edges connecting nodes or ports.
    pub edges: Vec<Edge>,
    /// Optional compound group hierarchy descriptors (for multi-level nested containers).
    pub groups: Vec<Group>,
    /// Optional previous layout snapshot for low-churn incremental updates.
    pub previous_layout: Option<PreviousLayout>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_abi_discriminant_roundtrips_and_rejects_out_of_range_values() {
        // The TS codec mirrors these exact discriminants, so each variant must decode at its
        // documented value and every value past the last variant must be rejected.
        let sides = [
            (0_u8, PortSide::Auto),
            (1, PortSide::North),
            (2, PortSide::East),
            (3, PortSide::South),
            (4, PortSide::West),
        ];
        for (raw, expected) in sides {
            assert_eq!(PortSide::from_u8(raw), Some(expected), "PortSide {raw}");
            assert_eq!(expected as u8, raw, "PortSide {expected:?} discriminant");
        }
        for raw in 5..=255_u8 {
            assert_eq!(PortSide::from_u8(raw), None, "PortSide must reject {raw}");
        }

        let constraints = [
            (0_u8, PortConstraint::Free),
            (1, PortConstraint::FixedSide),
            (2, PortConstraint::FixedOrder),
            (3, PortConstraint::FixedPosition),
            (4, PortConstraint::FixedRatio),
        ];
        for (raw, expected) in constraints {
            assert_eq!(
                PortConstraint::from_u8(raw),
                Some(expected),
                "PortConstraint {raw}"
            );
            assert_eq!(expected as u8, raw, "PortConstraint {expected:?}");
        }
        for raw in 5..=255_u8 {
            assert_eq!(
                PortConstraint::from_u8(raw),
                None,
                "PortConstraint must reject {raw}"
            );
        }

        let placements = [
            (0_u8, LabelPlacement::Center),
            (1, LabelPlacement::Head),
            (2, LabelPlacement::Tail),
        ];
        for (raw, expected) in placements {
            assert_eq!(
                LabelPlacement::from_u8(raw),
                Some(expected),
                "LabelPlacement {raw}"
            );
            assert_eq!(expected as u8, raw, "LabelPlacement {expected:?}");
        }
        for raw in 3..=255_u8 {
            assert_eq!(
                LabelPlacement::from_u8(raw),
                None,
                "LabelPlacement must reject {raw}"
            );
        }
    }

    #[test]
    fn builder_defaults_and_overrides_are_applied() {
        let node = Node::new(7, 120.0, 48.0);
        assert_eq!(node.id, 7);
        assert_eq!((node.width, node.height), (120.0, 48.0));
        assert_eq!(node.group_id, None);
        assert_eq!(node.layer_hint, None);
        assert_eq!(node.port_constraint, PortConstraint::FixedOrder);

        let configured = Node::new(8, 90.0, 30.0)
            .with_group(3)
            .with_layer_hint(5)
            .with_port_constraint(PortConstraint::FixedRatio);
        assert_eq!(configured.group_id, Some(3));
        assert_eq!(configured.layer_hint, Some(5));
        assert_eq!(configured.port_constraint, PortConstraint::FixedRatio);

        let port = Port::new(1, 2, PortSide::South, 4).with_offset(12.5, -3.0);
        assert_eq!(port.id, 1);
        assert_eq!(port.node_index, 2);
        assert_eq!(port.side, PortSide::South);
        assert_eq!(port.order, 4);
        assert_eq!((port.offset_x, port.offset_y), (12.5, -3.0));

        let group = Group::new(9);
        assert_eq!(group.parent_group, None);
        assert_eq!(Group::with_parent(10, 9).parent_group, Some(9));

        let edge = Edge::new(0, 1, 2);
        assert_eq!(edge.source_port, None);
        assert_eq!(edge.target_port, None);
        assert_eq!(edge.label_placement, LabelPlacement::Center);
        assert_eq!((edge.label_width, edge.label_height), (0.0, 0.0));

        let ported = Edge::with_ports(3, 0, 4, 1, 5)
            .with_label(64.0, 18.0)
            .with_label_placement(LabelPlacement::Tail);
        assert_eq!(ported.source_port, Some(4));
        assert_eq!(ported.target_port, Some(5));
        assert_eq!((ported.label_width, ported.label_height), (64.0, 18.0));
        assert_eq!(ported.label_placement, LabelPlacement::Tail);
    }
}

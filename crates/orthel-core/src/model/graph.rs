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
        }
    }

    /// Attach a rectangular label box `(width, height)` for automatic obstacle-avoiding placement.
    #[must_use]
    pub const fn with_label(mut self, width: f32, height: f32) -> Self {
        self.label_width = width;
        self.label_height = height;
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

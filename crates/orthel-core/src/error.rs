//! Error types for `orthel-core`.

use core::fmt;

/// Errors returned when validating or laying out a graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrthelError {
    /// A node width or height is non-finite or negative.
    InvalidNodeDimensions {
        /// Index of the offending node.
        node_index: usize,
    },
    /// A port references a node index that does not exist.
    InvalidPortOwner {
        /// Index of the offending port.
        port_index: usize,
        /// Referenced node index.
        node_id: u32,
    },
    /// A port has non-finite explicit coordinates.
    InvalidPortOffset {
        /// Index of the offending port.
        port_index: usize,
    },
    /// An edge references a source or target node that does not exist.
    InvalidEdgeEndpoint {
        /// Index of the offending edge.
        edge_index: usize,
        /// Referenced node index.
        node_id: u32,
    },
    /// An edge references a port index that does not exist or does not belong to the endpoint node.
    InvalidEdgePort {
        /// Index of the offending edge.
        edge_index: usize,
        /// Referenced port index.
        port_id: u32,
    },
    /// An edge has negative or non-finite label dimensions.
    InvalidEdgeLabel {
        /// Index of the offending edge.
        edge_index: usize,
    },
    /// A group hierarchy contains a cycle in `parent_group` links.
    InvalidGroupHierarchy {
        /// Identifier of a group involved in the cycle.
        group_id: u32,
    },
    /// A layout option spacing or stability weight is non-finite or out of bounds.
    InvalidOptions,
}

impl fmt::Display for OrthelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNodeDimensions { node_index } => {
                write!(f, "node {node_index} has negative or non-finite dimensions")
            }
            Self::InvalidPortOwner {
                port_index,
                node_id,
            } => {
                write!(f, "port {port_index} references unknown node {node_id}")
            }
            Self::InvalidPortOffset { port_index } => {
                write!(f, "port {port_index} has non-finite offset coordinates")
            }
            Self::InvalidEdgeEndpoint {
                edge_index,
                node_id,
            } => {
                write!(f, "edge {edge_index} references unknown node {node_id}")
            }
            Self::InvalidEdgePort {
                edge_index,
                port_id,
            } => {
                write!(f, "edge {edge_index} references invalid port {port_id}")
            }
            Self::InvalidEdgeLabel { edge_index } => {
                write!(
                    f,
                    "edge {edge_index} has negative or non-finite label dimensions"
                )
            }
            Self::InvalidGroupHierarchy { group_id } => {
                write!(f, "group {group_id} is part of a cyclic parent hierarchy")
            }
            Self::InvalidOptions => {
                write!(f, "layout options contain invalid or non-finite parameters")
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for OrthelError {}

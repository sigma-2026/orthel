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

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    #[test]
    fn every_variant_renders_a_distinct_human_readable_message() {
        // `Display` messages surface to users in the JS SDK, so each variant must name the
        // offending index/id and must not be blank.
        let cases = [
            (
                OrthelError::InvalidNodeDimensions { node_index: 3 },
                "node 3",
            ),
            (
                OrthelError::InvalidPortOwner {
                    port_index: 1,
                    node_id: 42,
                },
                "port 1",
            ),
            (OrthelError::InvalidPortOffset { port_index: 7 }, "port 7"),
            (
                OrthelError::InvalidEdgeEndpoint {
                    edge_index: 2,
                    node_id: 9,
                },
                "edge 2",
            ),
            (
                OrthelError::InvalidEdgePort {
                    edge_index: 5,
                    port_id: 11,
                },
                "edge 5",
            ),
            (OrthelError::InvalidEdgeLabel { edge_index: 4 }, "edge 4"),
            (
                OrthelError::InvalidGroupHierarchy { group_id: 8 },
                "group 8",
            ),
            (OrthelError::InvalidOptions, "options"),
        ];

        let mut seen: alloc::vec::Vec<alloc::string::String> = alloc::vec::Vec::new();
        for (err, needle) in cases {
            let msg = format!("{err}");
            assert!(
                !msg.is_empty(),
                "error {err:?} must render a non-empty message"
            );
            assert!(
                msg.contains(needle),
                "error {err:?} should mention `{needle}`, got `{msg}`"
            );
            assert!(
                !seen.contains(&msg),
                "error {err:?} reuses another variant's message `{msg}`"
            );
            seen.push(msg);
        }
        assert_eq!(seen.len(), 8, "all eight variants must be covered");
    }

    #[test]
    fn invalid_port_owner_reports_both_port_and_node() {
        let msg = format!(
            "{}",
            OrthelError::InvalidPortOwner {
                port_index: 17,
                node_id: 250,
            }
        );
        assert!(msg.contains("17"), "message must include the port index");
        assert!(msg.contains("250"), "message must include the node id");
    }
}

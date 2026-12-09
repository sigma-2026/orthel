//! Clean-room graph data model, layout options, validation, and output types.
//!
//! # Organization
//! - [`graph`]: Input graph topology (`Graph`, `Node`, `Port`, `PortSide`, `PortConstraint`, `Edge`)
//! - [`history`]: Mental-Map prior layout snapshots (`PreviousLayout`, `PreviousNodePos`)
//! - [`options`]: Layout configuration (`LayoutOptions`)
//! - [`result`]: Computed layout outputs & metrics (`LayoutResult`, `NodePlacement`, `PortPlacement`, `EdgeRoute`, `GroupBounds`, `LayoutMetrics`)
//! - [`validate`]: Structural & numeric precondition validation

mod graph;
mod history;
mod options;
mod result;
pub(crate) mod validate;

pub use crate::geom::{Direction, Point};
pub use graph::{Edge, Graph, Group, LabelPlacement, Node, Port, PortConstraint, PortSide};
pub use history::{PreviousLayout, PreviousNodePos};
pub use options::{
    LayeringStrategy, LayoutAlgorithm, LayoutOptions, PlacementStrategy, MAX_CROSSING_SWEEPS,
};
pub use result::{
    EdgeRoute, GroupBounds, LayoutMetrics, LayoutResult, NodePlacement, PortPlacement,
};

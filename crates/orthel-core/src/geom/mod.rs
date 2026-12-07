//! Pure 2D geometry, canonical axis projection, and `no_std` math utilities.
//!
//! # Responsibility
//! Single source of truth for coordinate-system conversions (`Direction`, `AxisFrame`),
//! 2D primitives (`Point`, `Rect`), and deterministic `no_std` floating-point math.
//! Keeps every layout stage free of duplicated `if horizontal` branching.

mod direction;
mod frame;
pub(crate) mod math;
mod point;

pub use direction::Direction;
pub(crate) use frame::AxisFrame;
pub use point::Point;
pub(crate) use point::Rect;

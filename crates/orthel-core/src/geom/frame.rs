//! Canonical `(primary, secondary)` coordinate frame for directional layout.
//!
//! All placement algorithms operate along a unified primary (layer progression)
//! and secondary (in-layer ordering) axis, then project back to world `(x, y)`
//! through [`AxisFrame`].

use super::Direction;

/// Projects between world `(x, y)` / `(width, height)` coordinates and canonical
/// `(primary, secondary)` layout coordinates for a given [`Direction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AxisFrame {
    horizontal: bool,
    reversed: bool,
}

impl AxisFrame {
    /// Construct a projection frame for `direction`.
    #[inline]
    pub(crate) const fn new(direction: Direction) -> Self {
        Self {
            horizontal: direction.is_horizontal(),
            reversed: direction.is_reversed(),
        }
    }

    /// Project world `(width, height)` into `(primary_extent, secondary_extent)`.
    #[inline]
    pub(crate) const fn dims(self, width: f32, height: f32) -> (f32, f32) {
        if self.horizontal {
            (width, height)
        } else {
            (height, width)
        }
    }

    /// Extract the secondary coordinate from world `(x, y)`.
    #[inline]
    pub(crate) const fn secondary_of(self, x: f32, y: f32) -> f32 {
        if self.horizontal {
            y
        } else {
            x
        }
    }

    /// Map canonical `(primary_coord, secondary_coord)` for an item of `primary_dim`
    /// inside a layout of `total_primary` span into world `(x, y)`.
    #[inline]
    pub(crate) fn to_world_origin(
        self,
        primary_coord: f32,
        primary_dim: f32,
        secondary_coord: f32,
        total_primary: f32,
    ) -> (f32, f32) {
        let p = if self.reversed {
            total_primary - primary_coord - primary_dim
        } else {
            primary_coord
        };
        if self.horizontal {
            (p, secondary_coord)
        } else {
            (secondary_coord, p)
        }
    }

    /// Map canonical `(total_primary, total_secondary)` into world `(width, height)`.
    #[inline]
    pub(crate) const fn to_world_bounds(
        self,
        total_primary: f32,
        total_secondary: f32,
    ) -> (f32, f32) {
        if self.horizontal {
            (total_primary, total_secondary)
        } else {
            (total_secondary, total_primary)
        }
    }
}

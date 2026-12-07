//! 2D point and axis-aligned bounding rectangle primitives.

/// A 2D point in layout coordinate space.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f32,
    /// Vertical coordinate.
    pub y: f32,
}

impl Point {
    /// Construct a new 2D point.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Internal axis-aligned bounding box used for group aggregation and spatial checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub(crate) min_x: f32,
    pub(crate) min_y: f32,
    pub(crate) max_x: f32,
    pub(crate) max_y: f32,
}

impl Rect {
    /// Create a bounding rectangle from top-left origin and extents.
    #[inline]
    pub(crate) fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            min_x: x,
            min_y: y,
            max_x: x + width,
            max_y: y + height,
        }
    }

    /// Expand this rectangle in-place to enclose `other`.
    #[inline]
    pub(crate) fn expand(&mut self, other: Self) {
        if other.min_x < self.min_x {
            self.min_x = other.min_x;
        }
        if other.min_y < self.min_y {
            self.min_y = other.min_y;
        }
        if other.max_x > self.max_x {
            self.max_x = other.max_x;
        }
        if other.max_y > self.max_y {
            self.max_y = other.max_y;
        }
    }

    /// Return a new rectangle expanded outward on all four sides by `pad`.
    #[inline]
    pub(crate) fn padded(self, pad: f32) -> (f32, f32, f32, f32) {
        let x = self.min_x - pad;
        let y = self.min_y - pad;
        let width = (self.max_x - self.min_x) + pad * 2.0;
        let height = (self.max_y - self.min_y) + pad * 2.0;
        (x, y, width, height)
    }
}

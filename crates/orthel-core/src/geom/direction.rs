//! Primary layout flow direction and canonical orientation helpers.

/// Primary layout flow direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Direction {
    /// Left-to-right flow (default for workflow & node-based canvases).
    #[default]
    Right = 0,
    /// Top-to-bottom flow (classic flowchart / hierarchy).
    Down = 1,
    /// Right-to-left flow.
    Left = 2,
    /// Bottom-to-top flow.
    Up = 3,
}

impl Direction {
    /// Decode from a raw ABI discriminant byte.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Right),
            1 => Some(Self::Down),
            2 => Some(Self::Left),
            3 => Some(Self::Up),
            _ => None,
        }
    }

    /// Returns `true` when the primary progression axis is horizontal (`Right` or `Left`).
    #[must_use]
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// Returns `true` when progression runs toward decreasing world coordinates (`Left` or `Up`).
    #[must_use]
    pub const fn is_reversed(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

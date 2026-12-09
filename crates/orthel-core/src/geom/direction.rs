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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discriminants_roundtrip_and_out_of_range_values_are_rejected() {
        let cases = [
            (0_u8, Direction::Right),
            (1, Direction::Down),
            (2, Direction::Left),
            (3, Direction::Up),
        ];
        for (raw, expected) in cases {
            assert_eq!(Direction::from_u8(raw), Some(expected));
            assert_eq!(expected as u8, raw, "ABI discriminant for {expected:?}");
        }
        for raw in 4..=255_u8 {
            assert_eq!(Direction::from_u8(raw), None, "must reject {raw}");
        }
    }

    #[test]
    fn axis_and_reversal_predicates_agree_with_the_documented_meaning() {
        assert!(Direction::Right.is_horizontal() && Direction::Left.is_horizontal());
        assert!(!Direction::Down.is_horizontal() && !Direction::Up.is_horizontal());

        assert!(Direction::Left.is_reversed() && Direction::Up.is_reversed());
        assert!(!Direction::Right.is_reversed() && !Direction::Down.is_reversed());

        assert_eq!(Direction::default(), Direction::Right);
    }
}

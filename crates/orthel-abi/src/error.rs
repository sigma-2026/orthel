//! Binary ABI decoding error types.

use core::fmt;

/// Error returned when decoding an `OTHL` binary buffer fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiError {
    /// Input buffer ended before the expected byte count.
    UnexpectedEof,
    /// Header magic did not match `b"OTHL"`.
    InvalidMagic,
    /// Unsupported protocol version.
    UnsupportedVersion(u32),
    /// Invalid enum discriminant byte.
    InvalidDiscriminant,
}

impl fmt::Display for AbiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of OTHL binary buffer"),
            Self::InvalidMagic => write!(f, "invalid OTHL magic header"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported OTHL ABI version {v}"),
            Self::InvalidDiscriminant => write!(f, "invalid enum discriminant in OTHL buffer"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for AbiError {}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    #[test]
    fn every_variant_renders_a_distinct_message_naming_the_problem() {
        let cases = [
            (AbiError::UnexpectedEof, "unexpected end"),
            (AbiError::InvalidMagic, "invalid OTHL magic"),
            (AbiError::InvalidDiscriminant, "invalid enum discriminant"),
        ];

        let mut seen: alloc::vec::Vec<alloc::string::String> = alloc::vec::Vec::new();
        for (err, needle) in cases {
            let msg = format!("{err}");
            assert!(msg.contains(needle), "`{msg}` should mention `{needle}`");
            assert!(!seen.contains(&msg), "duplicate message `{msg}`");
            seen.push(msg);
        }

        // The version variant must surface the offending version number.
        let msg = format!("{}", AbiError::UnsupportedVersion(99));
        assert!(
            msg.contains("99"),
            "message must name the bad version: {msg}"
        );
        assert!(
            !seen.contains(&msg),
            "version message must not collide with others"
        );
        assert_eq!(seen.len() + 1, 4, "all four variants must be exercised");
    }
}

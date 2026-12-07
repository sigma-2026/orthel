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

//! Bounds-checked, overflow-safe little-endian binary reader and writer cursors.

use alloc::vec::Vec;

use crate::error::AbiError;

/// Little-endian binary writer backed by a pre-sized `Vec<u8>`.
pub(crate) struct ByteWriter {
    buf: Vec<u8>,
}

impl ByteWriter {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    #[inline(never)]
    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    #[inline(never)]
    pub(crate) fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    #[inline]
    pub(crate) fn write_f32(&mut self, value: f32) {
        self.write_u32(value.to_bits());
    }

    pub(crate) fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}

/// Bounds-checked little-endian binary reader over an immutable byte slice.
pub(crate) struct ByteReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    /// Remaining unread bytes in the buffer.
    #[inline]
    pub(crate) const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.offset)
    }

    /// Verify that at least `count * record_bytes` remain before allocating `Vec::with_capacity`.
    /// Prevents OOM panics when decoding malformed or adversarial counts.
    #[inline(never)]
    pub(crate) fn ensure_records(&self, count: usize, record_bytes: usize) -> Result<(), AbiError> {
        let required = count
            .checked_mul(record_bytes)
            .ok_or(AbiError::UnexpectedEof)?;
        if required > self.remaining() {
            return Err(AbiError::UnexpectedEof);
        }
        Ok(())
    }

    #[inline(never)]
    pub(crate) fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], AbiError> {
        let end = self.offset.checked_add(N).ok_or(AbiError::UnexpectedEof)?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(AbiError::UnexpectedEof)?;
        let mut out = [0_u8; N];
        for (dst, &src) in out.iter_mut().zip(slice) {
            *dst = src;
        }
        self.offset = end;
        Ok(out)
    }

    #[inline(never)]
    pub(crate) fn read_u32(&mut self) -> Result<u32, AbiError> {
        Ok(u32::from_le_bytes(self.read_bytes::<4>()?))
    }

    /// Read the next little-endian `u32` after section bounds have been verified via [`Self::ensure_records`].
    #[inline(never)]
    pub(crate) fn next_u32(&mut self) -> u32 {
        let end = self.offset.saturating_add(4);
        let b = self.bytes.get(self.offset..end).unwrap_or(&[]);
        self.offset = end;
        if b.len() == 4 {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            0
        }
    }

    #[inline]
    pub(crate) fn next_f32(&mut self) -> f32 {
        f32::from_bits(self.next_u32())
    }

    /// Read a `u32` enum discriminant after section bounds have been verified, rejecting values > 255.
    #[inline(never)]
    pub(crate) fn next_discriminant(&mut self) -> Result<u8, AbiError> {
        u8::try_from(self.next_u32()).map_err(|_| AbiError::InvalidDiscriminant)
    }

    #[inline]
    pub(crate) fn read_f32(&mut self) -> Result<f32, AbiError> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    /// Read a `u32` enum discriminant, rejecting out-of-range values (> 255).
    #[inline(never)]
    pub(crate) fn read_discriminant(&mut self) -> Result<u8, AbiError> {
        let raw = self.read_u32()?;
        u8::try_from(raw).map_err(|_| AbiError::InvalidDiscriminant)
    }
}

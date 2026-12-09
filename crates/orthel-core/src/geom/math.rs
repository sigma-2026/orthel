//! Deterministic `no_std`-compatible floating-point math helpers.

/// Shared geometric epsilon for collinearity and coordinate comparisons.
pub(crate) const EPS: f32 = 1e-3;

/// `no_std`-safe absolute value for `f32` (compiles to a single `f32.abs` in WASM).
#[inline]
pub(crate) fn abs_f32(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

/// Panic-free clamp avoiding `f32::clamp`'s `Debug` formatting path (`flt2dec` bloat in WASM).
#[inline(never)]
pub(crate) fn clamp_f32(x: f32, min: f32, max: f32) -> f32 {
    if x < min {
        min
    } else if x > max {
        max
    } else {
        x
    }
}

/// Shared non-inlined `f32::total_cmp` wrapper to avoid repeating bit-twiddling
/// comparison code at every `sort_by` closure in WASM.
#[inline(never)]
pub(crate) fn cmp_f32(a: f32, b: f32) -> core::cmp::Ordering {
    a.total_cmp(&b)
}

/// `no_std`-safe Newton–Raphson square root for non-negative `f32`.
/// Uses IEEE-754 exponent-halving initial guess so 4 iterations converge to full
/// 24-bit `f32` precision across the entire finite range (`1e-38 .. 1e38`).
#[inline(never)]
pub(crate) fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let mut guess = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    for _ in 0..4 {
        guess = 0.5 * (guess + x / guess);
    }
    guess
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abs_clamp_and_sqrt_handle_edge_cases() {
        assert!((abs_f32(-3.5) - 3.5).abs() < 1e-6);
        assert!((abs_f32(0.0)).abs() < 1e-6);
        assert!((clamp_f32(-5.0, 0.0, 10.0) - 0.0).abs() < 1e-6);
        assert!((clamp_f32(15.0, 0.0, 10.0) - 10.0).abs() < 1e-6);
        assert!((clamp_f32(4.0, 0.0, 10.0) - 4.0).abs() < 1e-6);
        assert!((sqrt_f32(0.0)).abs() < 1e-6);
        assert!((sqrt_f32(-4.0)).abs() < 1e-6);
        assert!((sqrt_f32(f32::NAN)).abs() < 1e-6);
        assert!((sqrt_f32(25.0) - 5.0).abs() < 1e-6);
        assert!((sqrt_f32(1e-6) - 1e-3).abs() < 1e-6);
        assert!((sqrt_f32(1e6) - 1e3).abs() < 1e-3);
        assert!((sqrt_f32(1e8) - 1e4).abs() < 1e-2);
        assert!((sqrt_f32(1e9) - 31_622.777).abs() < 1e-2);
    }
}

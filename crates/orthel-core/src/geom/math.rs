//! Deterministic `no_std`-compatible floating-point math helpers.

/// Shared geometric epsilon for collinearity and coordinate comparisons.
pub(crate) const EPS: f32 = 1e-3;

/// `no_std`-safe absolute value for `f32`.
#[inline]
pub(crate) fn abs_f32(x: f32) -> f32 {
    if x < 0.0 {
        -x
    } else {
        x
    }
}

/// Panic-free clamp avoiding `f32::clamp`'s `Debug` formatting path (`flt2dec` bloat in WASM).
#[inline]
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
pub(crate) fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    let mut guess = x * 0.5 + 0.5;
    for _ in 0..8 {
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
        assert!((sqrt_f32(25.0) - 5.0).abs() < 1e-4);
    }
}

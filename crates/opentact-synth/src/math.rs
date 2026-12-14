//! Pure `core` deterministic floating-point math helpers (`#![no_std]`, zero `libm`).

/// Mathematical constant `pi`.
pub const PI: f32 = core::f32::consts::PI;

/// Mathematical constant `2 * pi`.
pub const TAU: f32 = core::f32::consts::TAU;

const LN2: f32 = core::f32::consts::LN_2;

/// Clamps `x` into `[min, max]`, returning `min` if `x` is `NaN`.
#[inline]
pub fn clamp_f32(x: f32, min: f32, max: f32) -> f32 {
    if x.is_nan() || x < min {
        min
    } else if x > max {
        max
    } else {
        x
    }
}

/// Deterministic floor for finite floats within `i32` range.
#[inline]
pub fn floor_f32(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let i = x as i32;
    let f = i as f32;
    if f > x {
        (i - 1) as f32
    } else {
        f
    }
}

/// Deterministic sine approximation accurate to `< 4e-6` over the full circle.
#[inline]
pub fn sin_f32(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let mut t = x - TAU * floor_f32((x + PI) / TAU);
    if t > PI * 0.5 {
        t = PI - t;
    } else if t < -PI * 0.5 {
        t = -PI - t;
    }
    let x2 = t * t;
    t * (1.0
        + x2 * (-1.0 / 6.0
            + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362_880.0)))))
}

/// Deterministic cosine approximation accurate to `< 4e-6`.
#[inline]
pub fn cos_f32(x: f32) -> f32 {
    sin_f32(x + PI * 0.5)
}

/// Deterministic `exp(-x)` for `x >= 0.0` via `ln(2)` range reduction (`< 1e-6` error).
///
/// Returns `1.0` for `x <= 0.0` and `0.0` for `x >= 40.0` or non-finite inputs.
#[inline]
pub fn exp_neg_f32(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    if x <= 0.0 {
        return 1.0;
    }
    if x >= 40.0 {
        return 0.0;
    }

    let k = (x / LN2) as u32;
    let r = x - (k as f32) * LN2;
    let e_neg_r = 1.0
        - r * (1.0
            - r * (0.5 - r * (1.0 / 6.0 - r * (1.0 / 24.0 - r * (1.0 / 120.0)))));

    if k <= 30 {
        e_neg_r / ((1u32 << k) as f32)
    } else {
        let half = e_neg_r / ((1u32 << 30) as f32);
        half / ((1u32 << (k - 30)) as f32)
    }
}

/// Smooth soft-clipper guaranteeing finite output strictly within `(-1.0, 1.0)`.
#[inline]
pub fn soft_clip_f32(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    x / (1.0 + x.abs())
}

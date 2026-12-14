//! Anti-aliased tactile-band conditioning, impact/slide segmentation, and Goertzel spectral analysis.

use core::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

use opentact_core::Material;

/// Internal decimated analysis rate (4 kHz -> Nyquist 2 kHz for 10..400 Hz band).
pub const ANALYSIS_SR_HZ: u32 = 4_000;

/// Number of Goertzel spectral bins covering `10..=400 Hz` in `5 Hz` steps.
pub const GOERTZEL_BINS: usize = 79;

/// Minimum frequency of the Goertzel spectral bank in Hertz.
pub const GOERTZEL_MIN_HZ: f32 = 10.0;

/// Spacing between Goertzel frequency bins in Hertz.
pub const GOERTZEL_STEP_HZ: f32 = 5.0;

/// Simple 2nd-order low-pass biquad used for anti-aliasing before decimation.
#[derive(Debug, Clone, Copy)]
struct LowPassBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl LowPassBiquad {
    fn new(sample_rate_hz: f32, cutoff_hz: f32, q: f32) -> Self {
        let sr = sample_rate_hz.max(200.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.42);
        let omega = TAU * fc / sr;
        let sin_w = omega.sin();
        let cos_w = omega.cos();
        let alpha = sin_w / (2.0 * q.max(0.25));

        let b0 = (1.0 - cos_w) * 0.5;
        let b1 = 1.0 - cos_w;
        let b2 = (1.0 - cos_w) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Extracted gain-invariant physical descriptors of a normalized tactile recording.
#[derive(Debug, Clone)]
pub struct SignalFeatures {
    /// Peak-normalized Goertzel spectrum of the initial impact window (`sum == 1.0` when active).
    pub impact_spec: [f32; GOERTZEL_BINS],
    /// Peak-normalized Goertzel spectrum of the steady slide window (`sum == 1.0` when active).
    pub slide_spec: [f32; GOERTZEL_BINS],
    /// Dominant resonant frequency peak in `10..=400 Hz`.
    pub dominant_freq_hz: f32,
    /// RMS energy of the impact window on the peak-normalized signal.
    pub impact_rms_norm: f32,
    /// Peak amplitude of the impact window on the peak-normalized signal.
    pub impact_peak_norm: f32,
    /// RMS energy of the steady slide window on the peak-normalized signal.
    pub slide_rms_norm: f32,
    /// Ratio of steady slide RMS to impact peak (`0.0..=2.0`).
    pub slide_to_impact_ratio: f32,
    /// Normalized impact decay duration (`0.0` = ultra-fast damped, `1.0` = long ringing).
    pub impact_decay_norm: f32,
    /// Normalized impact attack sharpness (`0.0..=1.0`).
    pub attack_sharpness: f32,
    /// Second-harmonic energy ratio relative to fundamental `f0`.
    pub harmonic_ratio: f32,
    /// Normalized micro-grain peak / zero-crossing density in the slide window (`0.0..=1.0`).
    pub grain_rate: f32,
    /// Fraction of slide spectral energy in the `12..=120 Hz` stick-slip friction sub-band.
    pub low_band_ratio: f32,
}

/// Applies 4th-order anti-aliasing low-pass (`480 Hz`) and resamples to `ANALYSIS_SR_HZ` (`4 kHz`).
pub fn condition_and_decimate(samples: &[f32], sample_rate_hz: u32) -> (Vec<f32>, f32, f32) {
    if samples.is_empty() {
        return (Vec::new(), 0.0, 0.0);
    }

    let sr_f = (sample_rate_hz as f32).max(200.0);
    let mut raw_peak = 0.0f32;
    let mut sum_sq = 0.0f64;

    for &s in samples {
        let v = if s.is_finite() { s } else { 0.0 };
        raw_peak = raw_peak.max(v.abs());
        sum_sq += (v as f64) * (v as f64);
    }
    let raw_rms = (sum_sq / (samples.len() as f64)).sqrt() as f32;

    if raw_peak < 1e-6 {
        return (Vec::new(), raw_peak, raw_rms);
    }

    // 4th-order Butterworth anti-aliasing filter (< 480 Hz, strictly below Nyquist at 4 kHz).
    let cutoff = 480.0f32.min(sr_f * 0.42);
    let mut lp1 = LowPassBiquad::new(sr_f, cutoff, FRAC_1_SQRT_2);
    let mut lp2 = LowPassBiquad::new(sr_f, cutoff, FRAC_1_SQRT_2);

    let mut filtered = Vec::with_capacity(samples.len());
    for &s in samples {
        let v = if s.is_finite() { s } else { 0.0 };
        filtered.push(lp2.process(lp1.process(v)));
    }

    let decimated = if sample_rate_hz == ANALYSIS_SR_HZ {
        filtered
    } else {
        let out_len = (((samples.len() as f64) * (ANALYSIS_SR_HZ as f64) / (sample_rate_hz as f64))
            .round() as usize)
            .max(1);
        let ratio = (samples.len() as f64) / (out_len as f64);
        let mut out = Vec::with_capacity(out_len);

        if ratio >= 1.25 {
            // Block average after anti-aliasing LP for clean downsampling.
            for k in 0..out_len {
                let start = ((k as f64) * ratio).floor() as usize;
                let end = ((((k + 1) as f64) * ratio).ceil() as usize)
                    .min(filtered.len())
                    .max(start + 1);
                let slice = &filtered[start.min(filtered.len() - 1)..end];
                let sum: f32 = slice.iter().copied().sum();
                out.push(sum / (slice.len() as f32));
            }
        } else {
            // Linear interpolation for rates <= 4 kHz or slight ratios.
            let last_idx = filtered.len() - 1;
            for k in 0..out_len {
                let pos = (k as f64) * ratio;
                let idx = (pos.floor() as usize).min(last_idx);
                let next = (idx + 1).min(last_idx);
                let frac = (pos - (idx as f64)) as f32;
                out.push(filtered[idx] * (1.0 - frac) + filtered[next] * frac);
            }
        }
        out
    };

    (decimated, raw_peak, raw_rms)
}

/// Peak-normalizes a slice into a new `Vec<f32>`. Returns `None` if signal energy is near zero.
pub fn normalize_peak(samples: &[f32]) -> Option<Vec<f32>> {
    let peak = samples
        .iter()
        .map(|s| if s.is_finite() { s.abs() } else { 0.0 })
        .fold(0.0f32, f32::max);
    if peak < 1e-6 {
        return None;
    }
    let inv = 1.0 / peak;
    Some(
        samples
            .iter()
            .map(|&s| if s.is_finite() { s * inv } else { 0.0 })
            .collect(),
    )
}

fn slice_rms_and_peak(slice: &[f32]) -> (f32, f32) {
    if slice.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f32;
    for &s in slice {
        let v = if s.is_finite() { s } else { 0.0 };
        peak = peak.max(v.abs());
        sum_sq += (v as f64) * (v as f64);
    }
    let rms = (sum_sq / (slice.len() as f64)).sqrt() as f32;
    (rms, peak)
}

/// Computes normalized Goertzel magnitude spectrum across `10..=400 Hz` (5 Hz spacing).
pub fn goertzel_spectrum(samples: &[f32], sample_rate_hz: u32) -> [f32; GOERTZEL_BINS] {
    let mut spec = [0.0f32; GOERTZEL_BINS];
    let n = samples.len();
    if n < 8 {
        return spec;
    }

    // Cap analysis window length to ~1600 samples for fast deterministic evaluation.
    let work = if n > 1600 { &samples[..1600] } else { samples };
    let m = work.len();
    let sr = sample_rate_hz as f32;
    let denom = (m - 1).max(1) as f32;

    let mut total = 0.0f32;
    for (bin_idx, slot) in spec.iter_mut().enumerate() {
        let freq = GOERTZEL_MIN_HZ + (bin_idx as f32) * GOERTZEL_STEP_HZ;
        let omega = TAU * freq / sr;
        let coeff = 2.0 * omega.cos();

        let mut q1 = 0.0f32;
        let mut q2 = 0.0f32;
        for (i, &x) in work.iter().enumerate() {
            let win = 0.5 * (1.0 - (2.0 * PI * (i as f32) / denom).cos());
            let q0 = coeff * q1 - q2 + x * win;
            q2 = q1;
            q1 = q0;
        }
        let power = (q1 * q1 + q2 * q2 - coeff * q1 * q2).max(0.0);
        let mag = power.sqrt();
        *slot = mag;
        total += mag;
    }

    if total > 1e-9 {
        let inv = 1.0 / total;
        for v in &mut spec {
            *v *= inv;
        }
    }
    spec
}

/// Extracts [`SignalFeatures`] from a peak-normalized `4 kHz` signal.
pub fn extract_features(norm: &[f32]) -> SignalFeatures {
    let len = norm.len();
    if len < 16 {
        return SignalFeatures {
            impact_spec: [0.0; GOERTZEL_BINS],
            slide_spec: [0.0; GOERTZEL_BINS],
            dominant_freq_hz: 100.0,
            impact_rms_norm: 0.0,
            impact_peak_norm: 0.0,
            slide_rms_norm: 0.0,
            slide_to_impact_ratio: 0.0,
            impact_decay_norm: 0.3,
            attack_sharpness: 0.3,
            harmonic_ratio: 0.0,
            grain_rate: 0.0,
            low_band_ratio: 0.0,
        };
    }

    // 1. Short-time RMS envelope (5 ms window, 2.5 ms hop).
    let win = 20usize.min(len);
    let hop = 10usize.min(win.max(1));
    let mut env = Vec::with_capacity((len / hop) + 1);
    let mut pos = 0usize;
    while pos < len {
        let end = (pos + win).min(len);
        let (rms, _) = slice_rms_and_peak(&norm[pos..end]);
        env.push(rms);
        pos += hop;
    }

    let max_env = env.iter().copied().fold(0.0f32, f32::max);
    let search_frames = ((env.len() * 45) / 100).max(1).min(env.len());
    let onset_frame = env[..search_frames]
        .iter()
        .position(|&v| v >= 0.25 * max_env)
        .unwrap_or(0);
    let onset_sample = (onset_frame * hop).min(len - 1);

    // 2. Partition into initial impact window and steady slide window.
    let (impact_slice, slide_slice) = if len >= 1_400 {
        let impact_end = (onset_sample + 720).min(len); // 180 ms @ 4 kHz
        let s_start = impact_end.max((len * 30) / 100).min(len.saturating_sub(16));
        let s_end = ((len * 80) / 100).max(s_start + 1).min(len);
        (&norm[onset_sample..impact_end], &norm[s_start..s_end])
    } else {
        let s_start = (onset_sample + (len - onset_sample) / 2).min(len.saturating_sub(8));
        (&norm[onset_sample..len], &norm[s_start..len])
    };

    let (impact_rms_norm, impact_peak_norm) = slice_rms_and_peak(impact_slice);
    let (slide_rms_norm, _) = slice_rms_and_peak(slide_slice);
    let slide_to_impact_ratio = (slide_rms_norm / impact_peak_norm.max(1e-4)).clamp(0.0, 2.0);

    // 3. Impact decay time -> damping estimate.
    let imp_env_start = onset_frame.min(env.len().saturating_sub(1));
    let imp_env_end = ((onset_sample + 800) / hop).max(imp_env_start + 1).min(env.len());
    let imp_env = &env[imp_env_start..imp_env_end];
    let (peak_idx_rel, peak_val) = imp_env
        .iter()
        .enumerate()
        .fold((0usize, 0.0f32), |(bi, bv), (i, &v)| {
            if v > bv {
                (i, v)
            } else {
                (bi, bv)
            }
        });
    let thresh = peak_val * 0.28;
    let decay_frames = imp_env[peak_idx_rel..]
        .iter()
        .position(|&v| v < thresh)
        .unwrap_or_else(|| imp_env[peak_idx_rel..].len());
    let decay_s = ((decay_frames * hop) as f32) / (ANALYSIS_SR_HZ as f32);
    // TactileSynth: decay_s = 0.015 + (1 - damping) * 0.14 => (1 - damping) in [0, 1].
    let impact_decay_norm = ((decay_s - 0.015) / 0.14).clamp(0.0, 1.0);

    // Attack sharpness: fraction of impact energy occurring within first 12 ms.
    let early_end = (onset_sample + 48).min(len);
    let (_, early_peak) = slice_rms_and_peak(&norm[onset_sample..early_end]);
    let attack_sharpness = (early_peak / impact_peak_norm.max(1e-4)).clamp(0.0, 1.0);

    // 4. Goertzel spectra on impact & slide windows.
    let impact_spec = goertzel_spectrum(impact_slice, ANALYSIS_SR_HZ);
    let slide_spec = goertzel_spectrum(slide_slice, ANALYSIS_SR_HZ);

    // Impact transient directly excites the surface modal resonance without stick-slip slide bias;
    // fall back to slide spectrum only if the recording has negligible impact energy.
    let w_impact = if impact_peak_norm >= 0.20 { 0.80 } else { 0.20 };
    let w_slide = 1.0 - w_impact;

    let mut best_bin = 0usize;
    let mut best_val = -1.0f32;
    for b in 0..GOERTZEL_BINS {
        let combined = w_impact * impact_spec[b] + w_slide * slide_spec[b];
        if combined > best_val {
            best_val = combined;
            best_bin = b;
        }
    }
    let dominant_freq_hz =
        (GOERTZEL_MIN_HZ + (best_bin as f32) * GOERTZEL_STEP_HZ).clamp(10.0, 400.0);

    // Second harmonic ratio (2 * f0 if within 400 Hz).
    let harm_hz = dominant_freq_hz * 2.0;
    let harmonic_ratio = if harm_hz <= 400.0 {
        let h_bin = (((harm_hz - GOERTZEL_MIN_HZ) / GOERTZEL_STEP_HZ).round() as usize)
            .min(GOERTZEL_BINS - 1);
        (impact_spec[h_bin] / impact_spec[best_bin].max(1e-5)).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // 5. Micro-grain density & stick-slip friction in slide window.
    let grain_rate = if slide_slice.len() >= 8 {
        let mut zc = 0usize;
        let mut peaks = 0usize;
        let threshold = slide_rms_norm * 0.45;
        for i in 1..slide_slice.len().saturating_sub(1) {
            let a = slide_slice[i - 1];
            let b = slide_slice[i];
            let c = slide_slice[i + 1];
            if (a <= 0.0 && b > 0.0) || (a >= 0.0 && b < 0.0) {
                zc += 1;
            }
            if b.abs() > threshold && b.abs() >= a.abs() && b.abs() >= c.abs() {
                peaks += 1;
            }
        }
        let dur_s = (slide_slice.len() as f32) / (ANALYSIS_SR_HZ as f32);
        let peak_hz = (peaks as f32) / dur_s.max(1e-3);
        let zc_hz = (zc as f32) / dur_s.max(1e-3);
        ((0.65 * (peak_hz / 260.0)) + (0.35 * (zc_hz / 450.0))).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Sub-band `12..=120 Hz` (bins 0..=22, 10..=120 Hz) vs full 10..=400 Hz in slide window.
    let low_band_ratio: f32 = slide_spec[..=22].iter().copied().sum::<f32>().clamp(0.0, 1.0);

    SignalFeatures {
        impact_spec,
        slide_spec,
        dominant_freq_hz,
        impact_rms_norm,
        impact_peak_norm,
        slide_rms_norm,
        slide_to_impact_ratio,
        impact_decay_norm,
        attack_sharpness,
        harmonic_ratio,
        grain_rate,
        low_band_ratio,
    }
}

/// Computes an initial physics-based [`Material`] estimate from [`SignalFeatures`].
pub fn initial_material_estimate(f: &SignalFeatures) -> Material {
    // Smooth/metallic or click surfaces have low slide_to_impact_ratio; rough surfaces have >= 0.25.
    let roughness = ((f.slide_to_impact_ratio - 0.03) / 0.34).clamp(0.02, 0.98);
    let damping = (1.0 - f.impact_decay_norm).clamp(0.05, 0.95);
    let transient_impact = (1.0 / (1.0 + f.slide_to_impact_ratio * 2.2) * 0.75
        + 0.25 * f.attack_sharpness)
        .clamp(0.10, 0.98);
    let stiffness = (0.55 * f.attack_sharpness + 0.45 * (f.harmonic_ratio * 1.8).min(1.0))
        .clamp(0.10, 0.98);
    let grain_density = (0.60 * f.grain_rate + 0.40 * roughness).clamp(0.02, 0.98);
    let friction = (0.65 * f.low_band_ratio + 0.35 * roughness * (1.0 - 0.3 * stiffness))
        .clamp(0.05, 0.95);

    Material {
        roughness,
        grain_density,
        friction,
        stiffness,
        damping,
        transient_impact,
        resonant_freq_hz: f.dominant_freq_hz.clamp(10.0, 400.0),
        thermal: None,
    }
}

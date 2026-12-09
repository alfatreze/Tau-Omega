//! Pure-Rust local cover conditioning:
//! - Auto-framing: uniform scanner border trimming and unfolded tape J-card front cover extraction.
//! - Quality scoring & enhancement: smart Lanczos3 upscaling, gentle de-yellowing, soft auto-levels,
//!   subtle vibrance recovery, and edge-aware sharpening when a cover falls below quality thresholds.

use crate::{ErrorCode, TauError, game_art::GameArtKind, image};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CoverEnhanceConfig {
    #[cfg_attr(feature = "serde", serde(default = "default_true"))]
    pub auto_frame: bool,
    #[cfg_attr(feature = "serde", serde(default = "default_true"))]
    pub auto_optimize: bool,
    #[cfg_attr(feature = "serde", serde(default = "default_min_short_side"))]
    pub min_short_side: u32,
}

#[cfg(feature = "serde")]
const fn default_true() -> bool {
    true
}

#[cfg(feature = "serde")]
const fn default_min_short_side() -> u32 {
    240
}

impl Default for CoverEnhanceConfig {
    fn default() -> Self {
        Self {
            auto_frame: true,
            auto_optimize: true,
            min_short_side: 240,
        }
    }
}

impl CoverEnhanceConfig {
    pub fn sanitized(self) -> Self {
        Self {
            auto_frame: self.auto_frame,
            auto_optimize: self.auto_optimize,
            min_short_side: self.min_short_side.clamp(96, 600),
        }
    }

    pub fn is_enabled(self) -> bool {
        self.auto_frame || self.auto_optimize
    }

    pub fn cache_tag(self) -> String {
        let cfg = self.sanitized();
        format!(
            "v2_f{}_o{}_s{}",
            u8::from(cfg.auto_frame),
            u8::from(cfg.auto_optimize),
            cfg.min_short_side
        )
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CoverReport {
    pub source_width: u32,
    pub source_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub trimmed_borders: bool,
    pub extracted_jcard_front: bool,
    pub optimized_quality: bool,
    pub quality_score: u8,
    pub actions: Vec<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub crop_rect: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityMetrics {
    pub score: u8,
    pub p1: u8,
    pub p2: u8,
    pub p98: u8,
    pub p99: u8,
    pub mean_sat: f32,
    pub sharpness: f32,
    pub yellow_cast: f32,
    pub low_res: bool,
    pub low_contrast: bool,
    pub soft: bool,
    pub yellowed: bool,
}

#[inline]
fn luma(rgb: &[u8]) -> f32 {
    0.299 * f32::from(rgb[0]) + 0.587 * f32::from(rgb[1]) + 0.114 * f32::from(rgb[2])
}

/// Evaluates resolution, dynamic range, sharpness, saturation, and paper yellowing (`0..=100`).
pub fn assess_quality(width: u32, height: u32, rgb: &[u8], min_short_side: u32) -> QualityMetrics {
    let n = (width as usize).saturating_mul(height as usize);
    if width == 0 || height == 0 || rgb.len() < n * 3 {
        return QualityMetrics {
            score: 0,
            p1: 0,
            p2: 0,
            p98: 255,
            p99: 255,
            mean_sat: 0.0,
            sharpness: 0.0,
            yellow_cast: 0.0,
            low_res: true,
            low_contrast: true,
            soft: true,
            yellowed: false,
        };
    }

    let mut hist = [0usize; 256];
    let mut sat_sum = 0.0f64;
    let mut lumas = Vec::with_capacity(n);

    for px in rgb[..n * 3].as_chunks::<3>().0 {
        let y = luma(px);
        let yi = y.round().clamp(0.0, 255.0) as usize;
        hist[yi] += 1;
        lumas.push(y);

        let max_c = px[0].max(px[1]).max(px[2]);
        let min_c = px[0].min(px[1]).min(px[2]);
        if max_c > 0 {
            sat_sum += f64::from(max_c - min_c) / f64::from(max_c);
        }
    }

    let percentile = |frac: f64| -> u8 {
        let target = ((n as f64) * frac).ceil() as usize;
        let mut acc = 0usize;
        for (i, &c) in hist.iter().enumerate() {
            acc += c;
            if acc >= target.max(1) {
                return i as u8;
            }
        }
        255
    };

    let p1 = percentile(0.01);
    let p2 = percentile(0.02);
    let p98 = percentile(0.98);
    let p99 = percentile(0.99);
    let p85 = percentile(0.85) as f32;
    let mean_sat = (sat_sum / n as f64) as f32;

    // Yellow cast over bright, near-neutral pixels (top 15% luminance with moderate chroma).
    let mut hi_r = 0.0f64;
    let mut hi_g = 0.0f64;
    let mut hi_b = 0.0f64;
    let mut hi_count = 0usize;
    for (idx, px) in rgb[..n * 3].as_chunks::<3>().0.iter().enumerate() {
        if lumas[idx] >= p85 {
            let max_c = px[0].max(px[1]).max(px[2]);
            let min_c = px[0].min(px[1]).min(px[2]);
            if max_c - min_c <= 65 {
                hi_r += f64::from(px[0]);
                hi_g += f64::from(px[1]);
                hi_b += f64::from(px[2]);
                hi_count += 1;
            }
        }
    }
    let yellow_cast = if hi_count > 16 {
        (((hi_r + hi_g) * 0.5 - hi_b) / hi_count as f64) as f32
    } else {
        0.0
    };

    // Mean 4-neighbor Laplacian magnitude on interior pixels.
    let w = width as usize;
    let h = height as usize;
    let mut lap_sum = 0.0f64;
    let mut lap_count = 0usize;
    if w >= 3 && h >= 3 {
        let stride_y = (h / 180).max(1);
        let stride_x = (w / 180).max(1);
        let mut y = 1;
        while y + 1 < h {
            let mut x = 1;
            while x + 1 < w {
                let c = lumas[y * w + x];
                let avg = 0.25
                    * (lumas[y * w + x - 1]
                        + lumas[y * w + x + 1]
                        + lumas[(y - 1) * w + x]
                        + lumas[(y + 1) * w + x]);
                lap_sum += f64::from((c - avg).abs());
                lap_count += 1;
                x += stride_x;
            }
            y += stride_y;
        }
    }
    let sharpness = if lap_count > 0 {
        (lap_sum / lap_count as f64) as f32 * 4.0
    } else {
        0.0
    };

    let short_side = width.min(height);
    let low_res = short_side < min_short_side;
    let spread = p98.saturating_sub(p2);
    let low_contrast = spread < 170 || p2 > 32 || p98 < 205;
    let soft = sharpness < 14.0;
    let yellowed = yellow_cast > 12.0;

    let mut score: f32 = 100.0;
    if short_side < min_short_side {
        let gap = (min_short_side - short_side) as f32 / min_short_side as f32;
        score -= (gap * 38.0).min(38.0);
    }
    if spread < 190 {
        score -= ((190 - spread) as f32 * 0.20).min(24.0);
    }
    if p2 > 28 {
        score -= (f32::from(p2 - 28) * 0.22).min(10.0);
    }
    if p98 < 215 {
        score -= (f32::from(215 - p98) * 0.22).min(10.0);
    }
    if sharpness < 14.0 {
        score -= ((14.0 - sharpness) * 1.4).min(18.0);
    }
    if yellow_cast > 12.0 {
        score -= ((yellow_cast - 12.0) * 0.45).min(14.0);
    }

    QualityMetrics {
        score: score.round().clamp(0.0, 100.0) as u8,
        p1,
        p2,
        p98,
        p99,
        mean_sat,
        sharpness,
        yellow_cast,
        low_res,
        low_contrast,
        soft,
        yellowed,
    }
}

fn crop_rgb(rgb: &[u8], src_w: u32, x0: u32, y0: u32, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for y in y0..y0 + h {
        let row_start = ((y * src_w + x0) as usize) * 3;
        let row_end = row_start + (w as usize) * 3;
        out.extend_from_slice(&rgb[row_start..row_end]);
    }
    out
}

fn median_u8(mut vals: Vec<u8>) -> u8 {
    vals.sort_unstable();
    vals[vals.len() / 2]
}

fn estimate_edge_color(rgb: &[u8], w: usize, h: usize) -> [u8; 3] {
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();
    let rim_y = 2.min(h);
    let rim_x = 2.min(w);
    let step_x = (w / 48).max(1);
    let step_y = (h / 48).max(1);

    for y in (0..rim_y).chain(h.saturating_sub(rim_y)..h) {
        let mut x = 0;
        while x < w {
            let at = (y * w + x) * 3;
            rs.push(rgb[at]);
            gs.push(rgb[at + 1]);
            bs.push(rgb[at + 2]);
            x += step_x;
        }
    }
    for x in (0..rim_x).chain(w.saturating_sub(rim_x)..w) {
        let mut y = 0;
        while y < h {
            let at = (y * w + x) * 3;
            rs.push(rgb[at]);
            gs.push(rgb[at + 1]);
            bs.push(rgb[at + 2]);
            y += step_y;
        }
    }
    [median_u8(rs), median_u8(gs), median_u8(bs)]
}

#[inline]
fn dist_rgb(px: &[u8], bg: [u8; 3]) -> u16 {
    px[0].abs_diff(bg[0]) as u16 + px[1].abs_diff(bg[1]) as u16 + px[2].abs_diff(bg[2]) as u16
}

fn is_uniform_row(rgb: &[u8], w: usize, y: usize, bg: [u8; 3]) -> bool {
    let row = &rgb[y * w * 3..(y + 1) * w * 3];
    let mut near = 0usize;
    let mut sum_l = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut count = 0usize;
    let step = (w / 120).max(1);
    let mut x = 0;
    while x < w {
        let px = &row[x * 3..x * 3 + 3];
        if dist_rgb(px, bg) <= 30 {
            near += 1;
        }
        let lum = f64::from(luma(px));
        sum_l += lum;
        sum_l2 += lum * lum;
        count += 1;
        x += step;
    }
    if count == 0 {
        return false;
    }
    let ratio = near as f64 / count as f64;
    let mean = sum_l / count as f64;
    let var = (sum_l2 / count as f64 - mean * mean).max(0.0);
    // Flat scanner strip matching the outer rim color OR ultra-flat edge band.
    (ratio >= 0.92 && var <= 180.0) || (ratio >= 0.80 && var <= 18.0)
}

fn is_uniform_col(rgb: &[u8], w: usize, h: usize, x: usize, bg: [u8; 3]) -> bool {
    let mut near = 0usize;
    let mut sum_l = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut count = 0usize;
    let step = (h / 120).max(1);
    let mut y = 0;
    while y < h {
        let at = (y * w + x) * 3;
        let px = &rgb[at..at + 3];
        if dist_rgb(px, bg) <= 30 {
            near += 1;
        }
        let lum = f64::from(luma(px));
        sum_l += lum;
        sum_l2 += lum * lum;
        count += 1;
        y += step;
    }
    if count == 0 {
        return false;
    }
    let ratio = near as f64 / count as f64;
    let mean = sum_l / count as f64;
    let var = (sum_l2 / count as f64 - mean * mean).max(0.0);
    (ratio >= 0.92 && var <= 180.0) || (ratio >= 0.80 && var <= 18.0)
}

fn trim_uniform_borders(
    w: u32,
    h: u32,
    rgb: &[u8],
    min_keep_frac: f64,
    min_axis_removed_frac: f64,
) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
    let (wi, hi) = (w as usize, h as usize);
    if wi < 48 || hi < 48 {
        return None;
    }
    let bg = estimate_edge_color(rgb, wi, hi);
    let mut top = 0usize;
    let mut bottom = hi;
    let mut left = 0usize;
    let mut right = wi;

    let max_trim_y = ((hi as f64) * (1.0 - min_keep_frac) * 0.6).floor() as usize;
    let max_trim_x = ((wi as f64) * (1.0 - min_keep_frac) * 0.6).floor() as usize;

    while top < max_trim_y && top + 48 < bottom && is_uniform_row(rgb, wi, top, bg) {
        top += 1;
    }
    while hi - bottom < max_trim_y && top + 48 < bottom && is_uniform_row(rgb, wi, bottom - 1, bg) {
        bottom -= 1;
    }
    while left < max_trim_x && left + 48 < right && is_uniform_col(rgb, wi, hi, left, bg) {
        left += 1;
    }
    while wi - right < max_trim_x && left + 48 < right && is_uniform_col(rgb, wi, hi, right - 1, bg)
    {
        right -= 1;
    }

    let nw = (right - left) as u32;
    let nh = (bottom - top) as u32;
    if nw < 48 || nh < 48 {
        return None;
    }
    if (f64::from(nw) / f64::from(w)) < min_keep_frac
        || (f64::from(nh) / f64::from(h)) < min_keep_frac
    {
        return None;
    }
    let removed_x = 1.0 - f64::from(nw) / f64::from(w);
    let removed_y = 1.0 - f64::from(nh) / f64::from(h);
    if removed_x < min_axis_removed_frac && removed_y < min_axis_removed_frac {
        return None;
    }

    Some((
        left as u32,
        top as u32,
        nw,
        nh,
        crop_rgb(rgb, w, left as u32, top as u32, nw, nh),
    ))
}

fn mean3_rgb(rgb: &[u8], base_idx: usize) -> [f32; 3] {
    let i0 = base_idx * 3;
    let i1 = i0 + 3;
    let i2 = i0 + 6;
    [
        (f32::from(rgb[i0]) + f32::from(rgb[i1]) + f32::from(rgb[i2])) / 3.0,
        (f32::from(rgb[i0 + 1]) + f32::from(rgb[i1 + 1]) + f32::from(rgb[i2 + 1])) / 3.0,
        (f32::from(rgb[i0 + 2]) + f32::from(rgb[i1 + 2]) + f32::from(rgb[i2 + 2])) / 3.0,
    ]
}

fn f32_rgb_l1_mean(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()) / 3.0
}

fn region_luma_std(rgb: &[u8], w: usize, h: usize, x0: usize, x1: usize) -> f64 {
    if x1 <= x0 || h == 0 {
        return 0.0;
    }
    let step_x = ((x1 - x0) / 48).max(1);
    let step_y = (h / 96).max(1);
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    let mut count = 0usize;
    let mut y = 0;
    while y < h {
        let mut x = x0;
        while x < x1 {
            let at = (y * w + x) * 3;
            let l = f64::from(luma(&rgb[at..at + 3]));
            sum += l;
            sum2 += l * l;
            count += 1;
            x += step_x;
        }
        y += step_y;
    }
    if count == 0 {
        return 0.0;
    }
    let mean = sum / count as f64;
    (sum2 / count as f64 - mean * mean).max(0.0).sqrt()
}

fn percentile_f64(slice: &[f64], frac: f64) -> f64 {
    if slice.is_empty() {
        return 0.0;
    }
    let mut sorted = slice.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = (((sorted.len() - 1) as f64) * frac.clamp(0.0, 1.0)).round() as usize;
    sorted[idx]
}

/// Computes skew-tolerant 16-band vertical fold-seam strength and band coverage for each column `x`.
fn compute_seam_profile(w: usize, h: usize, rgb: &[u8]) -> (Vec<f64>, Vec<f64>) {
    const BANDS: usize = 16;
    if w < 16 || h < 32 {
        return (vec![0.0; w], vec![0.0; w]);
    }

    let mut row_lumas = Vec::with_capacity(w * h);
    for px in rgb[..w * h * 3].as_chunks::<3>().0 {
        row_lumas.push(luma(px));
    }

    let mut band_val = vec![vec![0.0f64; w]; BANDS];
    for (b, slot) in band_val.iter_mut().enumerate() {
        let y0 = (b * h) / BANDS;
        let y1 = (((b + 1) * h) / BANDS).max(y0 + 1).min(h);
        let rows = (y1 - y0) as f64;
        let mut combined = vec![0.0f64; w];

        for x in 4..w - 4 {
            let mut sum_c = 0.0f64;
            let mut sum_s = 0.0f64;
            let mut sum_abs_s = 0.0f64;
            let mut sum_vd = 0.0f64;

            for y in y0..y1 {
                let row_idx = y * w;
                let lm = mean3_rgb(rgb, row_idx + x - 4);
                let rm = mean3_rgb(rgb, row_idx + x + 2);
                let c_at = (row_idx + x) * 3;
                let center = [
                    f32::from(rgb[c_at]),
                    f32::from(rgb[c_at + 1]),
                    f32::from(rgb[c_at + 2]),
                ];
                let avg = [
                    0.5 * (lm[0] + rm[0]),
                    0.5 * (lm[1] + rm[1]),
                    0.5 * (lm[2] + rm[2]),
                ];
                let step = f32_rgb_l1_mean(rm, lm);
                let ridge = f32_rgb_l1_mean(center, avg);
                sum_c += f64::from(step.max(ridge * 1.15));

                let s = 0.5
                    * f64::from(
                        (row_lumas[row_idx + x + 2] + row_lumas[row_idx + x + 3])
                            - (row_lumas[row_idx + x - 3] + row_lumas[row_idx + x - 2]),
                    );
                sum_s += s;
                sum_abs_s += s.abs();

                let prev_y = if y > 0 { y - 1 } else { 0 };
                let vd = (row_lumas[row_idx + x] - row_lumas[prev_y * w + x]).abs();
                sum_vd += f64::from(vd);
            }

            let col_c = sum_c / rows;
            let col_s_coh = (sum_s / rows).abs() / (sum_abs_s / rows + 2.0);
            let col_vd = sum_vd / rows;
            let smooth_mult = if col_vd < 12.0 {
                1.25
            } else if col_vd > 24.0 {
                0.72
            } else {
                1.0
            };
            combined[x] = col_c * (0.75 + 0.55 * col_s_coh) * smooth_mult;
        }

        // Local 3px horizontal peak to tolerate sub-pixel wobble.
        for x in 1..w - 1 {
            slot[x] = combined[x - 1].max(combined[x]).max(combined[x + 1]);
        }
        slot[0] = combined[0];
        slot[w - 1] = combined[w - 1];
    }

    let lo_x = ((w as f64) * 0.08).floor() as usize;
    let hi_x = (((w as f64) * 0.92).ceil() as usize).clamp(lo_x + 1, w);
    let mut band_rel = vec![vec![0.0f64; w]; BANDS];
    for b in 0..BANDS {
        let med = percentile_f64(&band_val[b][lo_x..hi_x], 0.5).max(2.0);
        for x in 0..w {
            band_rel[b][x] = band_val[b][x] / med;
        }
    }

    let mut best_score = vec![0.0f64; w];
    let mut best_cov = vec![0.0f64; w];
    let mut rel_buf = [0.0f64; BANDS];

    for slope in -4i32..=4 {
        for x in 0..w {
            let mut hits = 0usize;
            for b in 0..BANDS {
                let frac = (b as f64) / ((BANDS - 1) as f64) - 0.5;
                let dx = (f64::from(slope) * frac).round() as isize;
                let idx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                let v = band_val[b][idx];
                let r = band_rel[b][idx];
                rel_buf[b] = r;
                if r >= 1.35 && v >= 5.0 {
                    hits += 1;
                }
            }
            let cov = hits as f64 / BANDS as f64;
            rel_buf.sort_by(|a, b| a.total_cmp(b));
            let trimmed_mean: f64 = rel_buf[2..BANDS - 2].iter().sum::<f64>() / (BANDS - 4) as f64;
            let s = trimmed_mean * (0.35 + 0.65 * cov);
            if s > best_score[x] {
                best_score[x] = s;
                best_cov[x] = cov;
            }
        }
    }

    (best_score, best_cov)
}

/// Extracts the portrait front cover panel from an unfolded cassette J-card scan
/// (full-back J-cards, short-flap UK inlays, 3-panel extended inlays, or spine+front scans).
/// Returns source-relative `(x0, y0, width, height, rgb)`.
fn extract_jcard_front(w: u32, h: u32, rgb: &[u8]) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
    let hf = f64::from(h.max(1));
    let aspect = f64::from(w) / hf;
    if aspect < 0.90 || w < 120 || h < 80 {
        return None;
    }

    let wi = w as usize;
    let hi = h as usize;
    let (score, cov) = compute_seam_profile(wi, hi, rgb);
    let lo_x = ((wi as f64) * 0.08).floor() as usize;
    let hi_x = (((wi as f64) * 0.92).ceil() as usize).clamp(lo_x + 1, wi);
    let med_s = percentile_f64(&score[lo_x..hi_x], 0.5).max(0.5);
    let p80_s = percentile_f64(&score[lo_x..hi_x], 0.80).max(0.5);

    let sw_min = ((hf * 0.11).round() as usize).max(12);
    let sw_max = ((hf * 0.21).round() as usize).max(sw_min + 2);

    let mut best_crop: Option<(f64, usize, usize)> = None;
    let mut consider = |s: f64, ratio_med: f64, ratio_p80: f64, x0: usize, x1: usize| {
        if x1 > x0 + 24 && (s / med_s) >= ratio_med && (s / p80_s) >= ratio_p80 {
            let replace = best_crop.is_none_or(|(bs, _, _)| s > bs);
            if replace {
                best_crop = Some((s, x0, x1));
            }
        }
    };

    if aspect >= 1.82 {
        // 3-panel extended J-card: [Back | Spine | Front | InnerFlap] or [Flap | Back | Spine | Front].
        let xl_lo = ((hf * 0.45).round() as usize).max(4);
        let xl_hi = wi.saturating_sub((hf * 1.15).round() as usize);
        for x_l in xl_lo..=xl_hi {
            if cov[x_l] < 0.45 {
                continue;
            }
            let xr_hi = (x_l + sw_max).min(wi.saturating_sub((hf * 0.55).round() as usize));
            for x_r in (x_l + sw_min)..=xr_hi {
                if cov[x_r] < 0.45 {
                    continue;
                }
                let xf_lo = x_r + (hf * 0.55).round() as usize;
                let xf_hi = (x_r + (hf * 0.80).round() as usize).min(wi.saturating_sub(8));
                for x_f in xf_lo..=xf_hi {
                    if cov[x_f] < 0.45 {
                        continue;
                    }
                    let sp_a = (x_r - x_l) as f64 / hf;
                    let fr_a = (x_f - x_r) as f64 / hf;
                    let prior = (1.0 - ((sp_a - 0.145) / 0.08).powi(2) * 0.25).max(0.5)
                        * (1.0 - ((fr_a - 0.64) / 0.18).powi(2) * 0.25).max(0.5);
                    let s = ((score[x_l] + score[x_r] + score[x_f]) / 3.0) * prior;
                    consider(s, 1.85, 1.55, x_r, x_f);
                }
            }
        }

        let xr_lo = (sw_min + 20).max(wi.saturating_sub((hf * 0.84).round() as usize));
        let xr_hi = wi.saturating_sub((hf * 0.55).round() as usize);
        for x_r in xr_lo..=xr_hi {
            if cov[x_r] < 0.50 {
                continue;
            }
            let xl_lo = x_r.saturating_sub(sw_max).max(12);
            let xl_hi = x_r.saturating_sub(sw_min);
            for x_l in xl_lo..=xl_hi {
                if cov[x_l] < 0.50 {
                    continue;
                }
                let sp_a = (x_r - x_l) as f64 / hf;
                let fr_a = (wi - x_r) as f64 / hf;
                let prior = (1.0 - ((sp_a - 0.145) / 0.08).powi(2) * 0.25).max(0.5)
                    * (1.0 - ((fr_a - 0.66) / 0.20).powi(2) * 0.25).max(0.5);
                let s = ((score[x_l] + score[x_r]) * 0.5) * prior * 0.90;
                consider(s, 1.85, 1.55, x_r, wi);
            }
        }
    } else if aspect >= 1.28 {
        // Full-back unfolded J-card: [Back | Spine | Front].
        let xr_lo = (sw_min + 20).max(wi.saturating_sub((hf * 0.84).round() as usize));
        let xr_hi = wi.saturating_sub((hf * 0.54).round() as usize);
        for x_r in xr_lo..=xr_hi {
            if cov[x_r] < 0.50 {
                continue;
            }
            let xl_lo = ((hf * 0.35).round() as usize).max(x_r.saturating_sub(sw_max));
            let xl_hi = x_r.saturating_sub(sw_min);
            for x_l in xl_lo..=xl_hi {
                let sp_a = (x_r - x_l) as f64 / hf;
                let fr_a = (wi - x_r) as f64 / hf;
                let prior = (1.0 - ((sp_a - 0.148) / 0.07).powi(2) * 0.30).max(0.5)
                    * (1.0 - ((fr_a - 0.68) / 0.20).powi(2) * 0.25).max(0.5);
                let s = (0.62 * score[x_r] + 0.38 * score[x_l]) * prior;
                consider(s, 1.65, 1.35, x_r, wi);
            }
        }
    } else {
        // Nearly-square J-card inlays (0.90 <= aspect < 1.28):
        // 1) Short-flap UK J-card: [Flap ~0.25H | Spine ~0.13H | Front ~0.64H].
        let flap_min = (hf * 0.18).round() as usize;
        let xr_lo = (sw_min + flap_min).max(wi.saturating_sub((hf * 0.72).round() as usize));
        let xr_hi = wi.saturating_sub((hf * 0.56).round() as usize);
        let short_sw_max = (hf * 0.175).round() as usize;
        for x_r in xr_lo..=xr_hi {
            let xl_lo = flap_min.max(x_r.saturating_sub(short_sw_max));
            let xl_hi = x_r.saturating_sub(sw_min);
            for x_l in xl_lo..=xl_hi {
                if cov[x_l].min(cov[x_r]) < 0.55 {
                    continue;
                }
                let sp_a = (x_r - x_l) as f64 / hf;
                let fr_a = (wi - x_r) as f64 / hf;
                let prior = (1.0 - ((sp_a - 0.132) / 0.045).powi(2) * 0.35).max(0.5)
                    * (1.0 - ((fr_a - 0.64) / 0.10).powi(2) * 0.35).max(0.5);
                let s = ((score[x_l] + score[x_r]) * 0.5) * prior;
                consider(s, 2.20, 1.75, x_r, wi);
            }
        }

        // 2) Spine + Front scan: [Spine ~0.115H | Front ~0.88H].
        let sp_lo = ((hf * 0.085).round() as usize).max(12);
        let sp_hi = ((hf * 0.165).round() as usize).min(wi / 3);
        for x_r in sp_lo..=sp_hi {
            if cov[x_r] < 0.62 {
                continue;
            }
            let left_std = region_luma_std(rgb, wi, hi, 0, x_r);
            let right_std = region_luma_std(rgb, wi, hi, x_r, wi);
            if left_std > right_std * 0.95 {
                continue;
            }
            let sp_a = x_r as f64 / hf;
            let prior = (1.0 - ((sp_a - 0.115) / 0.05).powi(2) * 0.25).max(0.6);
            let s = score[x_r] * prior;
            consider(s, 2.60, 1.85, x_r, wi);
        }
    }

    let (_, raw_x0, raw_x1) = best_crop?;
    // Trim 2px inside interior crease lines so fold artifacts do not hug the framed edges.
    let mut x0 = if raw_x0 > 0 {
        (raw_x0 + 2).min(raw_x1.saturating_sub(24))
    } else {
        raw_x0
    };
    let x1 = if raw_x1 < wi {
        raw_x1.saturating_sub(2).max(x0 + 24)
    } else {
        raw_x1
    };
    if x1 <= x0 + 24 {
        return None;
    }

    let panel_w = (x1 - x0) as u32;
    let mut panel = crop_rgb(rgb, w, x0 as u32, 0, panel_w, h);
    let mut y0 = 0u32;
    let mut final_w = panel_w;
    let mut final_h = h;
    if let Some((tx, ty, tw, th, trimmed)) = trim_uniform_borders(panel_w, h, &panel, 0.82, 0.015) {
        x0 += tx as usize;
        y0 += ty;
        final_w = tw;
        final_h = th;
        panel = trimmed;
    }
    Some((x0 as u32, y0, final_w, final_h, panel))
}

fn apply_quality_enhancements(
    w: u32,
    h: u32,
    rgb: &[u8],
    metrics: QualityMetrics,
    config: CoverEnhanceConfig,
) -> Result<(u32, u32, Vec<u8>, bool), TauError> {
    let mut cur_w = w;
    let mut cur_h = h;
    let mut buf = rgb.to_vec();
    let mut changed = false;

    // 1. Smart Lanczos3 upscale when below minimum short side.
    let short_side = cur_w.min(cur_h);
    if short_side < config.min_short_side && short_side >= 32 {
        let target_short = config.min_short_side.max(280);
        let scale = (f64::from(target_short) / f64::from(short_side)).min(2.0);
        let long_side = cur_w.max(cur_h);
        let capped_scale = scale.min(1024.0 / f64::from(long_side));
        let dw = (f64::from(cur_w) * capped_scale).round().max(1.0) as u32;
        let dh = (f64::from(cur_h) * capped_scale).round().max(1.0) as u32;
        if dw > cur_w || dh > cur_h {
            buf = image::resize_rgb8(&buf, cur_w, cur_h, dw, dh)?;
            cur_w = dw;
            cur_h = dh;
            changed = true;
        }
    }

    let n = (cur_w as usize) * (cur_h as usize);

    // 2. Gentle highlight de-yellowing if aged paper cast detected.
    if metrics.yellowed {
        let mut p85 = f32::from(metrics.p98) * 0.85;
        if p85 < 160.0 {
            p85 = 160.0;
        }
        let mut r_sum = 0.0f64;
        let mut g_sum = 0.0f64;
        let mut b_sum = 0.0f64;
        let mut cnt = 0usize;
        for px in buf.as_chunks::<3>().0 {
            if luma(px) >= p85 {
                let max_c = px[0].max(px[1]).max(px[2]);
                let min_c = px[0].min(px[1]).min(px[2]);
                if max_c - min_c <= 65 {
                    r_sum += f64::from(px[0]);
                    g_sum += f64::from(px[1]);
                    b_sum += f64::from(px[2]);
                    cnt += 1;
                }
            }
        }
        if cnt > 16 {
            let rm = r_sum / cnt as f64;
            let gm = g_sum / cnt as f64;
            let bm = b_sum / cnt as f64;
            let avg = (rm + gm + bm) / 3.0;
            let gain = |m: f64| -> f32 {
                if m <= 1.0 {
                    1.0
                } else {
                    let raw = (avg / m).clamp(0.90, 1.12);
                    (1.0 + (raw - 1.0) * 0.45) as f32
                }
            };
            let (gr, gg, gb) = (gain(rm), gain(gm), gain(bm));
            for px in buf.as_chunks_mut::<3>().0 {
                px[0] = (f32::from(px[0]) * gr).round().clamp(0.0, 255.0) as u8;
                px[1] = (f32::from(px[1]) * gg).round().clamp(0.0, 255.0) as u8;
                px[2] = (f32::from(px[2]) * gb).round().clamp(0.0, 255.0) as u8;
            }
            changed = true;
        }
    }

    // 3. Soft percentile luminance levels (65% blend toward [p1..p99] -> [0..255]).
    if metrics.low_contrast && metrics.p99 > metrics.p1.saturating_add(16) {
        let lo = f32::from(metrics.p1);
        let span = f32::from(metrics.p99 - metrics.p1).max(16.0);
        for px in buf.as_chunks_mut::<3>().0 {
            let y = luma(px).max(1.0);
            let stretched = ((y - lo) * (255.0 / span)).clamp(0.0, 255.0);
            let target_y = y + (stretched - y) * 0.65;
            let scale = (target_y / y).clamp(0.55, 1.85);
            for ch in px.iter_mut() {
                *ch = (f32::from(*ch) * scale).round().clamp(0.0, 255.0) as u8;
            }
        }
        changed = true;
    }

    // 4. Subtle vibrance recovery on washed-out scans.
    if metrics.mean_sat < 0.24 {
        for px in buf.as_chunks_mut::<3>().0 {
            let y = luma(px);
            let max_c = f32::from(px[0].max(px[1]).max(px[2]));
            let min_c = f32::from(px[0].min(px[1]).min(px[2]));
            let sat = if max_c > 0.0 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };
            let boost = 1.0 + 0.18 * (1.0 - sat);
            for ch in px.iter_mut() {
                let v = y + (f32::from(*ch) - y) * boost;
                *ch = v.round().clamp(0.0, 255.0) as u8;
            }
        }
        changed = true;
    }

    // 5. Edge-aware unsharp mask when soft or upscaled.
    if (metrics.soft || cur_w != w || cur_h != h) && cur_w >= 3 && cur_h >= 3 {
        let wi = cur_w as usize;
        let hi = cur_h as usize;
        let lumas: Vec<f32> = buf[..n * 3]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|px| luma(px))
            .collect();
        let amount = 0.50f32;
        let threshold = 4.0f32;
        for y in 1..hi - 1 {
            for x in 1..wi - 1 {
                let idx = y * wi + x;
                let blur = (lumas[(y - 1) * wi + x - 1]
                    + 2.0 * lumas[(y - 1) * wi + x]
                    + lumas[(y - 1) * wi + x + 1]
                    + 2.0 * lumas[y * wi + x - 1]
                    + 4.0 * lumas[idx]
                    + 2.0 * lumas[y * wi + x + 1]
                    + lumas[(y + 1) * wi + x - 1]
                    + 2.0 * lumas[(y + 1) * wi + x]
                    + lumas[(y + 1) * wi + x + 1])
                    / 16.0;
                let detail = lumas[idx] - blur;
                if detail.abs() > threshold {
                    let delta = detail * amount;
                    let at = idx * 3;
                    for ch in &mut buf[at..at + 3] {
                        *ch = (f32::from(*ch) + delta).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        changed = true;
    }

    Ok((cur_w, cur_h, buf, changed))
}

fn normalized_crop_rect(w: u32, h: u32, rect: [f32; 4]) -> Option<(u32, u32, u32, u32)> {
    if w < 24 || h < 24 || rect.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let nx = rect[0].clamp(0.0, 1.0);
    let ny = rect[1].clamp(0.0, 1.0);
    let nw = rect[2].clamp(0.0, 1.0 - nx);
    let nh = rect[3].clamp(0.0, 1.0 - ny);
    let px = (nx * w as f32).round() as u32;
    let py = (ny * h as f32).round() as u32;
    let px = px.min(w.saturating_sub(24));
    let py = py.min(h.saturating_sub(24));
    let pw = ((nw * w as f32).round() as u32).clamp(24, w - px);
    let ph = ((nh * h as f32).round() as u32).clamp(24, h - py);
    Some((px, py, pw, ph))
}

/// Frames (borders + unfolded tape J-card front, or an explicit `manual_crop`)
/// and conditionally optimizes plain RGB8 pixels.
pub fn enhance_rgb_with_crop(
    width: u32,
    height: u32,
    rgb: &[u8],
    kind: GameArtKind,
    config: CoverEnhanceConfig,
    manual_crop: Option<[f32; 4]>,
) -> Result<(u32, u32, Vec<u8>, CoverReport), TauError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(3))
        .ok_or_else(|| TauError::e(ErrorCode::UnsupportedCover, "cover dimensions overflow"))?;
    if width == 0 || height == 0 || rgb.len() != expected {
        return Err(TauError::e(
            ErrorCode::UnsupportedCover,
            "invalid RGB buffer size",
        ));
    }

    let cfg = config.sanitized();
    let mut cur_w = width;
    let mut cur_h = height;
    let mut cur_rgb = rgb.to_vec();
    let mut cx = 0u32;
    let mut cy = 0u32;
    let mut cw = width;
    let mut ch = height;
    let mut report = CoverReport {
        source_width: width,
        source_height: height,
        output_width: width,
        output_height: height,
        ..Default::default()
    };

    if let Some(rect) = manual_crop {
        if let Some((px, py, pw, ph)) = normalized_crop_rect(width, height, rect)
            && (px > 0 || py > 0 || pw < width || ph < height)
        {
            cur_rgb = crop_rgb(rgb, width, px, py, pw, ph);
            cur_w = pw;
            cur_h = ph;
            cx = px;
            cy = py;
            cw = pw;
            ch = ph;
            report.actions.push("Custom framed cover".into());
        }
    } else if cfg.auto_frame && kind == GameArtKind::Boxart {
        if let Some((tx, ty, tw, th, trimmed)) =
            trim_uniform_borders(cur_w, cur_h, &cur_rgb, 0.55, 0.02)
        {
            cx += tx;
            cy += ty;
            cw = tw;
            ch = th;
            cur_w = tw;
            cur_h = th;
            cur_rgb = trimmed;
            report.trimmed_borders = true;
            report.actions.push("Trimmed scanner borders".into());
        }
        if let Some((fx, fy, fw, fh, front)) = extract_jcard_front(cur_w, cur_h, &cur_rgb) {
            cx += fx;
            cy += fy;
            cw = fw;
            ch = fh;
            cur_w = fw;
            cur_h = fh;
            cur_rgb = front;
            report.extracted_jcard_front = true;
            report.actions.push("Extracted tape front cover".into());
        }
    }

    report.crop_rect = Some([
        cx as f32 / width as f32,
        cy as f32 / height as f32,
        cw as f32 / width as f32,
        ch as f32 / height as f32,
    ]);

    let metrics = assess_quality(cur_w, cur_h, &cur_rgb, cfg.min_short_side);
    report.quality_score = metrics.score;

    if cfg.auto_optimize && (metrics.score < 72 || metrics.low_res) {
        let (ow, oh, opt_rgb, did_opt) =
            apply_quality_enhancements(cur_w, cur_h, &cur_rgb, metrics, cfg)?;
        if did_opt {
            cur_w = ow;
            cur_h = oh;
            cur_rgb = opt_rgb;
            report.optimized_quality = true;
            let after = assess_quality(cur_w, cur_h, &cur_rgb, cfg.min_short_side);
            report.quality_score = after.score.max(metrics.score);
            report.actions.push("Optimized scan quality".into());
        }
    }

    report.output_width = cur_w;
    report.output_height = cur_h;
    Ok((cur_w, cur_h, cur_rgb, report))
}

/// Frames (borders + unfolded tape J-card front) and conditionally optimizes plain RGB8 pixels.
pub fn enhance_rgb(
    width: u32,
    height: u32,
    rgb: &[u8],
    kind: GameArtKind,
    config: CoverEnhanceConfig,
) -> Result<(u32, u32, Vec<u8>, CoverReport), TauError> {
    enhance_rgb_with_crop(width, height, rgb, kind, config, None)
}

/// Conditions raw JPEG/PNG cover bytes with optional manual crop coordinates.
/// Returns `(output_bytes, report, modified)`.
pub fn enhance_image_bytes_with_crop(
    bytes: &[u8],
    kind: GameArtKind,
    config: CoverEnhanceConfig,
    manual_crop: Option<[f32; 4]>,
) -> Result<(Vec<u8>, CoverReport, bool), TauError> {
    let cfg = config.sanitized();
    let Ok((width, height, rgb)) = image::decode_picture_rgb(bytes) else {
        return Ok((bytes.to_vec(), CoverReport::default(), false));
    };
    let has_manual_subrect = manual_crop.is_some_and(|rect| {
        normalized_crop_rect(width, height, rect)
            .is_some_and(|(px, py, pw, ph)| px > 0 || py > 0 || pw < width || ph < height)
    });
    if !cfg.is_enabled() && !has_manual_subrect {
        let metrics = assess_quality(width, height, &rgb, cfg.min_short_side);
        let report = CoverReport {
            source_width: width,
            source_height: height,
            output_width: width,
            output_height: height,
            quality_score: metrics.score,
            crop_rect: Some([0.0, 0.0, 1.0, 1.0]),
            ..Default::default()
        };
        return Ok((bytes.to_vec(), report, false));
    }

    let (out_w, out_h, out_rgb, report) =
        enhance_rgb_with_crop(width, height, &rgb, kind, cfg, manual_crop)?;
    let modified = report.trimmed_borders
        || report.extracted_jcard_front
        || report.optimized_quality
        || has_manual_subrect;
    if !modified {
        return Ok((bytes.to_vec(), report, false));
    }
    let w16 = u16::try_from(out_w)
        .map_err(|_| TauError::e(ErrorCode::UnsupportedCover, "enhanced cover too wide"))?;
    let h16 = u16::try_from(out_h)
        .map_err(|_| TauError::e(ErrorCode::UnsupportedCover, "enhanced cover too tall"))?;
    let png = image::rgb8_to_png(w16, h16, &out_rgb)?;
    Ok((png, report, true))
}

/// Conditions raw JPEG/PNG cover bytes. Returns `(output_bytes, report, modified)`.
/// Non-PNG/JPEG inputs (e.g., WebP/GIF) and already-clean covers pass through untouched (`modified = false`).
pub fn enhance_image_bytes(
    bytes: &[u8],
    kind: GameArtKind,
    config: CoverEnhanceConfig,
) -> Result<(Vec<u8>, CoverReport, bool), TauError> {
    enhance_image_bytes_with_crop(bytes, kind, config, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                out.extend_from_slice(&f(x, y));
            }
        }
        out
    }

    #[test]
    fn trims_uniform_scanner_borders_preserving_art() {
        let w = 340;
        let h = 420;
        let rgb = canvas(w, h, |x, y| {
            if x < 24 || x >= w - 24 || y < 28 || y >= h - 28 {
                [245, 245, 242]
            } else if ((x + y) / 12).is_multiple_of(2) {
                [210, 40, 30]
            } else {
                [25, 35, 190]
            }
        });
        let (ow, oh, _, report) = enhance_rgb(
            w,
            h,
            &rgb,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
        )
        .unwrap();
        assert!(report.trimmed_borders);
        assert!(!report.extracted_jcard_front);
        assert!((288..=296).contains(&ow), "unexpected trimmed width {ow}");
        assert!((360..=368).contains(&oh), "unexpected trimmed height {oh}");
    }

    #[test]
    fn extracts_front_panel_from_unfolded_tape_jcard_but_ignores_snaps() {
        let w = 780;
        let h = 360;
        // Back panel (0..480), spine (480..534), crisp divider seam at 534, portrait front cover (534..780, ~0.683 ratio).
        let rgb = canvas(w, h, |x, y| {
            if x < 480 {
                if ((x + y) / 16).is_multiple_of(2) {
                    [235, 235, 235]
                } else {
                    [200, 200, 200]
                }
            } else if x < 534 {
                [30, 30, 30]
            } else if x == 534 {
                [250, 250, 250]
            } else {
                let dx = x - 534;
                if ((dx / 8) + (y / 8)).is_multiple_of(2) {
                    [240, 200, 20]
                } else {
                    [20, 40, 180]
                }
            }
        });

        let (fw, fh, _, report) = enhance_rgb(
            w,
            h,
            &rgb,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
        )
        .unwrap();
        assert!(report.extracted_jcard_front);
        assert_eq!(fh, h);
        let ratio = f64::from(fw) / f64::from(fh);
        assert!(
            (0.58..=0.80).contains(&ratio),
            "expected portrait tape front ratio, got {ratio:.2} ({fw}x{fh})"
        );

        // Snap / screenshot should NEVER be J-card split even if wide.
        let (sw, sh, _, snap_rep) =
            enhance_rgb(w, h, &rgb, GameArtKind::Snap, CoverEnhanceConfig::default()).unwrap();
        assert!(!snap_rep.extracted_jcard_front);
        assert_eq!((sw, sh), (w, h));
    }

    #[test]
    fn extracts_short_flap_and_three_panel_middle_jcards_while_leaving_square_art() {
        // Short-flap UK J-card (404x395, aspect ~1.023): flap 0..95, spine 95..147, front 147..404 (~0.65H).
        let (w_sf, h_sf) = (404, 395);
        let no_opt = CoverEnhanceConfig {
            auto_frame: true,
            auto_optimize: false,
            min_short_side: 240,
        };
        let short_flap = canvas(w_sf, h_sf, |x, y| {
            if x < 95 {
                if ((x + y) / 14).is_multiple_of(2) {
                    [225, 225, 225]
                } else {
                    [180, 180, 180]
                }
            } else if x < 147 {
                [210, 45, 35]
            } else if x == 147 {
                [250, 250, 250]
            } else if ((x + y) / 16).is_multiple_of(2) {
                [35, 95, 210]
            } else {
                [240, 200, 30]
            }
        });
        let (fw, fh, _, sf_rep) =
            enhance_rgb(w_sf, h_sf, &short_flap, GameArtKind::Boxart, no_opt).unwrap();
        assert!(
            sf_rep.extracted_jcard_front,
            "short-flap should extract front: {sf_rep:?}"
        );
        assert_eq!(fh, h_sf);
        assert!(
            (248..=260).contains(&fw),
            "unexpected short-flap front width {fw}"
        );

        // 3-panel extended J-card (512x250, aspect 2.048): back 0..163, spine 163..200, front 200..364, flap 364..512.
        let (w_3p, h_3p) = (512, 250);
        let three_panel = canvas(w_3p, h_3p, |x, y| {
            if x < 163 {
                [24, 30, 70]
            } else if x < 200 {
                [245, 215, 45]
            } else if x < 364 {
                if ((x + y) / 12).is_multiple_of(2) {
                    [210, 40, 40]
                } else {
                    [20, 20, 20]
                }
            } else {
                [242, 225, 65]
            }
        });
        let (mw, mh, _, p3_rep) =
            enhance_rgb(w_3p, h_3p, &three_panel, GameArtKind::Boxart, no_opt).unwrap();
        assert!(
            p3_rep.extracted_jcard_front,
            "3-panel should extract middle front: {p3_rep:?}"
        );
        assert_eq!(mh, h_3p);
        assert!(
            (155..=170).contains(&mw),
            "unexpected 3-panel middle front width {mw}"
        );
        let crop = p3_rep.crop_rect.expect("crop_rect should be populated");
        assert!(
            crop[0] > 0.35 && crop[0] + crop[2] < 0.78,
            "expected middle panel, got {crop:?}"
        );

        // With auto-optimize enabled, the extracted 160x250 front is automatically upscaled cleanly.
        let (up_w, up_h, _, up_rep) = enhance_rgb(
            w_3p,
            h_3p,
            &three_panel,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
        )
        .unwrap();
        assert!(up_rep.extracted_jcard_front && up_rep.optimized_quality);
        assert!(up_w >= 240 && up_h > h_3p);

        // Full-back dark-on-dark J-card slightly under 1.50 aspect (512x342, aspect ~1.497).
        let (w_fb, h_fb) = (512, 342);
        let full_back = canvas(w_fb, h_fb, |x, y| {
            if x < 236 {
                if ((x + y) / 14).is_multiple_of(2) {
                    [28, 28, 34]
                } else {
                    [44, 44, 52]
                }
            } else if x < 280 {
                [56, 40, 44]
            } else if x == 280 {
                [240, 240, 240]
            } else if ((x + y) / 14).is_multiple_of(2) {
                [230, 175, 45]
            } else {
                [35, 65, 165]
            }
        });
        let (bw, bh, _, fb_rep) =
            enhance_rgb(w_fb, h_fb, &full_back, GameArtKind::Boxart, no_opt).unwrap();
        assert!(
            fb_rep.extracted_jcard_front,
            "full-back <1.5 aspect should extract: {fb_rep:?}"
        );
        assert_eq!(bh, h_fb);
        assert!(
            (222..=236).contains(&bw),
            "unexpected full-back front width {bw}"
        );

        // Square single boxart cover (493x512) without J-card panels must stay uncropped.
        let (w_sq, h_sq) = (493, 512);
        let square = canvas(w_sq, h_sq, |x, y| {
            let edge = x < 4 || x >= w_sq - 4 || y < 4 || y >= h_sq - 4;
            if edge {
                [200, 180, 140]
            } else if ((x + y) / 22).is_multiple_of(2) {
                [220, 110, 40]
            } else {
                [30, 50, 90]
            }
        });
        let (sw, sh, _, sq_rep) = enhance_rgb(
            w_sq,
            h_sq,
            &square,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
        )
        .unwrap();
        assert!(
            !sq_rep.extracted_jcard_front,
            "square cover was falsely split: {sq_rep:?}"
        );
        assert_eq!((sw, sh), (w_sq, h_sq));
    }

    #[test]
    fn applies_manual_crop_rect_and_reports_source_bounds() {
        let w = 400;
        let h = 300;
        let rgb = canvas(w, h, |x, _y| {
            if x >= 200 {
                [240, 240, 240]
            } else {
                [20, 20, 20]
            }
        });
        let (cw, ch, _, rep) = enhance_rgb_with_crop(
            w,
            h,
            &rgb,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
            Some([0.50, 0.0, 0.50, 1.0]),
        )
        .unwrap();
        assert!(!rep.extracted_jcard_front);
        assert!(rep.actions.iter().any(|a| a == "Custom framed cover"));
        assert!(rep.crop_rect.is_some());
        assert!(cw >= 200 && ch >= 300);
    }

    #[test]
    fn passes_high_quality_cover_untouched_and_optimizes_poor_scan() {
        let crisp = canvas(280, 380, |x, y| {
            if (x / 10 + y / 10).is_multiple_of(2) {
                [250, 250, 250]
            } else {
                [10, 15, 25]
            }
        });
        let png = image::rgb8_to_png(280, 380, &crisp).unwrap();
        let (out_bytes, rep, modified) =
            enhance_image_bytes(&png, GameArtKind::Boxart, CoverEnhanceConfig::default()).unwrap();
        assert!(
            !modified,
            "crisp cover should pass through untouched: {rep:?}"
        );
        assert_eq!(out_bytes, png);
        assert!(rep.quality_score >= 72);

        // Low-res, low-contrast, yellowed soft scan.
        let poor = canvas(120, 160, |x, y| {
            let v = 90 + (((x + y) / 24 % 2) * 35) as u8;
            [v + 28, v + 22, v - 10]
        });
        let before = assess_quality(120, 160, &poor, 240);
        let (ow, oh, opt_rgb, opt_rep) = enhance_rgb(
            120,
            160,
            &poor,
            GameArtKind::Boxart,
            CoverEnhanceConfig::default(),
        )
        .unwrap();
        assert!(opt_rep.optimized_quality);
        assert!(ow >= 240 && oh >= 320, "expected upscale, got {ow}x{oh}");
        let after = assess_quality(ow, oh, &opt_rgb, 240);
        assert!(
            after.score > before.score && (after.p98 - after.p2) > (before.p98 - before.p2),
            "expected measurable quality improvement: before={before:?}, after={after:?}"
        );
    }
}

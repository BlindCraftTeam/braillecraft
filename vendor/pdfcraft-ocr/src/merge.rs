//! From pdfcraft-ocr's merge.rs: only the box overlap and the comparison budget ocrs.rs uses.

/// Intersection over union of two `[left, top, right, bottom]` boxes. An empty intersection is
/// 0; degenerate or NaN boxes give 0 rather than panicking or poisoning the comparison.
pub fn iou(a: &[f32; 4], b: &[f32; 4]) -> f64 {
    let l = a[0].max(b[0]);
    let t = a[1].max(b[1]);
    let r = a[2].min(b[2]);
    let btm = a[3].min(b[3]);
    if !(r > l && btm > t) {
        return 0.0; // disjoint, touching, inverted, or NaN (all comparisons false)
    }
    let inter = (r - l) as f64 * (btm - t) as f64;
    let area = |x: &[f32; 4]| ((x[2] - x[0]).max(0.0) as f64) * ((x[3] - x[1]).max(0.0) as f64);
    let union = area(a) + area(b) - inter;
    if union <= 0.0 {
        return 0.0;
    }
    inter / union
}

/// The most primary×secondary word comparisons one ROVER merge will attempt. Known limit: a
/// merge over this cap is skipped — the primary reading stands alone, and the skip is noted,
/// never silent — so two enormous readings cannot turn the merge into quadratic work without
/// end. A real page is a few hundred words on each side, orders of magnitude under the cap.
pub const ROVER_MAX_COMPARISONS: usize = 100_000_000;

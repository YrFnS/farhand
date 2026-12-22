/// The largest even size inside `fit` with the picture's own shape. Never
/// larger than the picture, and the whole of it is always shown.
pub(crate) fn fitted(width: u32, height: u32, fit: Option<(u32, u32)>) -> (u32, u32) {
    let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let (most_w, most_h) = fit.map_or((w, h), |(a, b)| (w.min(a.into()), h.min(b.into())));
    // Colour is stored at half size, so sides are even: count in pairs. The
    // side that has to shrink more decides.
    let pairs = |side: u64, most: u64, other: u64| (side * most + other) / (2 * other);
    let (pairs_w, pairs_h) = if most_w * h <= most_h * w {
        (most_w / 2, pairs(h, most_w, w).min(most_h / 2))
    } else {
        (pairs(w, most_h, h).min(most_w / 2), most_h / 2)
    };
    ((pairs_w.max(1) * 2) as u32, (pairs_h.max(1) * 2) as u32)
}

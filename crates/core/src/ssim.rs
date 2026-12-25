//! How close two frames look, from 0 to 1. Used to check a shrunk video.

const BLOCK: usize = 8;

/// Mean structural similarity of two 8-bit brightness planes.
/// `stride` is the length of a row in bytes, which may be more than `width`.
pub fn ssim(a: Plane, b: Plane) -> f64 {
    assert_eq!((a.width, a.height), (b.width, b.height), "frames have the same size");
    let (mut sum, mut count) = (0.0, 0u32);
    for y in (0..=a.height.saturating_sub(BLOCK)).step_by(BLOCK / 2) {
        for x in (0..=a.width.saturating_sub(BLOCK)).step_by(BLOCK / 2) {
            sum += block(a, b, x, y);
            count += 1;
        }
    }
    if count == 0 { 1.0 } else { sum / count as f64 }
}

#[derive(Clone, Copy)]
pub struct Plane<'a> {
    pub bytes: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub stride: usize,
}

fn block(a: Plane, b: Plane, x: usize, y: usize) -> f64 {
    const C1: f64 = 6.5025; // (0.01 * 255)^2
    const C2: f64 = 58.5225; // (0.03 * 255)^2
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for row in y..(y + BLOCK).min(a.height) {
        let ra = &a.bytes[row * a.stride + x..][..BLOCK.min(a.width - x)];
        let rb = &b.bytes[row * b.stride + x..][..BLOCK.min(b.width - x)];
        for (&p, &q) in ra.iter().zip(rb) {
            let (p, q) = (p as u32, q as u32);
            sa += p;
            sb += q;
            saa += p * p;
            sbb += q * q;
            sab += p * q;
        }
    }
    let n = (BLOCK * BLOCK) as f64;
    let (ma, mb) = (sa as f64 / n, sb as f64 / n);
    let (va, vb, cov) = (saa as f64 / n - ma * ma, sbb as f64 / n - mb * mb, sab as f64 / n - ma * mb);
    ((2.0 * ma * mb + C1) * (2.0 * cov + C2)) / ((ma * ma + mb * mb + C1) * (va + vb + C2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(bytes: &[u8]) -> Plane<'_> {
        Plane { bytes, width: 64, height: 64, stride: 70 }
    }

    #[test]
    fn same_is_one_and_worse_is_lower() {
        let image: Vec<u8> = (0..70 * 64).map(|i| ((i * 37) % 251) as u8).collect();
        let slightly: Vec<u8> = image.iter().map(|p| p.saturating_add(3)).collect();
        let flat = vec![128; image.len()];
        assert!((ssim(plane(&image), plane(&image)) - 1.0).abs() < 1e-9);
        let near = ssim(plane(&image), plane(&slightly));
        assert!(near > 0.99 && near < 1.0, "{near}");
        assert!(ssim(plane(&image), plane(&flat)) < 0.1);
    }
}

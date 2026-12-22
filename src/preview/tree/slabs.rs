// Bounds select extrema of already rounded Float32 vertices. Widen before
// subtracting so every lane uses the same two f64 operations as a scalar ray.
use super::*;

pub(super) struct Ray<'a> {
    pub p: V,
    pub dir: &'a Direction,
}

impl Ray<'_> {
    #[inline]
    pub fn scalar(&self, node: &Node, best: f64) -> (u32, [f64; 4]) {
        let mut entries = [0.; 4];
        let mut mask = 0;
        'lane: for (lane, entry) in entries.iter_mut().enumerate() {
            let mut near = 0.0_f64;
            let mut far = best;
            for i in 0..3 {
                let lo = node.planes[i][0][lane] as f64;
                let hi = node.planes[i][1][lane] as f64;
                if self.dir.d[i] == 0. {
                    if self.p[i] < lo || self.p[i] > hi {
                        continue 'lane;
                    }
                    continue;
                }
                let a = (lo - self.p[i]) * self.dir.inv[i];
                let b = (hi - self.p[i]) * self.dir.inv[i];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            if near <= far && near.is_finite() {
                mask |= 1 << lane;
                *entry = near;
            }
        }
        (mask, entries)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx")]
    #[inline]
    pub unsafe fn avx(&self, node: &Node, best: f64) -> (u32, [f64; 4]) {
        use std::arch::x86_64::*;
        let mut near = _mm256_setzero_pd();
        let mut far = _mm256_set1_pd(best.min(f64::MAX));
        for i in 0..3 {
            let p = _mm256_set1_pd(self.p[i]);
            let inv = _mm256_set1_pd(self.dir.inv[i]);
            let side = self.dir.sign[i];
            // Each unaligned load reads exactly one four-element plane.
            let a = _mm256_cvtps_pd(_mm_loadu_ps(node.planes[i][side].as_ptr()));
            let b = _mm256_cvtps_pd(_mm_loadu_ps(node.planes[i][1 - side].as_ptr()));
            near = _mm256_max_pd(near, _mm256_mul_pd(_mm256_sub_pd(a, p), inv));
            far = _mm256_min_pd(far, _mm256_mul_pd(_mm256_sub_pd(b, p), inv));
        }
        let mut entries = [0.; 4];
        _mm256_storeu_pd(entries.as_mut_ptr(), near);
        let hits = _mm256_cmp_pd::<_CMP_LE_OQ>(near, far);
        (_mm256_movemask_pd(hits) as u32, entries)
    }

    // Two f64 pairs per plane, with the same operations and comparisons as avx.
    #[cfg(target_feature = "simd128")]
    #[inline(always)]
    pub fn simd128(&self, node: &Node, best: f64) -> (u32, [f64; 4]) {
        use std::arch::wasm32::*;
        let mut entries = [0.; 4];
        let mut mask = 0;
        for half in [0, 2] {
            let pair = |plane: &[f32; 4]| f64x2(plane[half] as f64, plane[half + 1] as f64);
            let mut near = f64x2_splat(0.);
            let mut far = f64x2_splat(best.min(f64::MAX));
            for i in 0..3 {
                let p = f64x2_splat(self.p[i]);
                let inv = f64x2_splat(self.dir.inv[i]);
                let side = self.dir.sign[i];
                let a = f64x2_mul(f64x2_sub(pair(&node.planes[i][side]), p), inv);
                let b = f64x2_mul(f64x2_sub(pair(&node.planes[i][1 - side]), p), inv);
                near = f64x2_pmax(near, a);
                far = f64x2_pmin(far, b);
            }
            entries[half] = f64x2_extract_lane::<0>(near);
            entries[half + 1] = f64x2_extract_lane::<1>(near);
            mask |= (i64x2_bitmask(f64x2_le(near, far)) as u32) << half;
        }
        (mask, entries)
    }
}

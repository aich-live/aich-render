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

    // Widen pairs before arithmetic. Share each origin and reciprocal splat
    // across both halves, leaving the near lanes packed until a fork.
    #[cfg(target_feature = "simd128")]
    #[inline(always)]
    pub fn simd128(&self, node: &Node, best: f64) -> (u32, Packed) {
        use std::arch::wasm32::*;
        let mut near = [f64x2_splat(0.); 2];
        let mut far = [f64x2_splat(best.min(f64::MAX)); 2];
        for i in 0..3 {
            let p = f64x2_splat(self.p[i]);
            let inv = f64x2_splat(self.dir.inv[i]);
            let side = self.dir.sign[i];
            for half in 0..2 {
                let distance = |plane: &[f32; 4]| {
                    // Each half has exactly eight readable bytes. Wasm permits unaligned loads.
                    let ptr = plane.as_ptr().wrapping_add(2 * half);
                    let pair = unsafe { v128_load64_zero(ptr.cast()) };
                    f64x2_mul(f64x2_sub(f64x2_promote_low_f32x4(pair), p), inv)
                };
                near[half] = f64x2_pmax(near[half], distance(&node.planes[i][side]));
                far[half] = f64x2_pmin(far[half], distance(&node.planes[i][1 - side]));
            }
        }
        let hits = |i: usize| i64x2_bitmask(f64x2_le(near[i], far[i])) as u32;
        (hits(0) | (hits(1) << 2), Packed(near))
    }
}

#[cfg(target_feature = "simd128")]
pub(super) struct Packed([std::arch::wasm32::v128; 2]);

#[cfg(target_feature = "simd128")]
impl From<Packed> for [f64; 4] {
    #[inline(always)]
    fn from(Packed([a, b]): Packed) -> Self {
        use std::arch::wasm32::f64x2_extract_lane;
        [
            f64x2_extract_lane::<0>(a),
            f64x2_extract_lane::<1>(a),
            f64x2_extract_lane::<0>(b),
            f64x2_extract_lane::<1>(b),
        ]
    }
}

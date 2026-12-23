// Vector operations for box and triangle tests: four Float32 lanes and pairs of Float64 lanes.
// WebAssembly and x86-64 use baseline instructions, other targets plain arrays. Each lane is
// one IEEE operation. Extrema expect ordered operands.
pub use imp::*;

#[cfg(target_feature = "simd128")]
mod imp {
    use std::arch::wasm32 as arch;
    pub use std::arch::wasm32::{
        f32x4_mul as mul4, f32x4_pmax as max4, f32x4_pmin as min4, f32x4_splat as splat4,
        f32x4_sub as sub4, f64x2_mul as mul2, f64x2_pmax as max2, f64x2_pmin as min2,
        f64x2_splat as splat2, f64x2_sub as sub2, v128 as Single, v128 as Double,
    };

    #[inline(always)]
    pub fn load4(v: &[f32; 4]) -> Single {
        // The source holds exactly sixteen bytes, and unaligned loads are allowed.
        unsafe { arch::v128_load(v.as_ptr().cast()) }
    }
    #[inline(always)]
    pub fn store4(v: Single) -> [f32; 4] {
        let mut out = [0.; 4];
        unsafe { arch::v128_store(out.as_mut_ptr().cast(), v) };
        out
    }
    #[inline(always)]
    pub fn store2(v: Double) -> [f64; 2] {
        [
            arch::f64x2_extract_lane::<0>(v),
            arch::f64x2_extract_lane::<1>(v),
        ]
    }
    #[inline(always)]
    pub fn widen2(v: &[f32; 2]) -> Double {
        // The source holds exactly eight bytes.
        arch::f64x2_promote_low_f32x4(unsafe { arch::v128_load64_zero(v.as_ptr().cast()) })
    }
    #[inline(always)]
    pub fn at_most4(a: Single, b: Single) -> u32 {
        arch::i32x4_bitmask(arch::f32x4_le(a, b)) as u32
    }
    #[inline(always)]
    pub fn below2(a: Double, b: Double) -> u32 {
        arch::i64x2_bitmask(arch::f64x2_lt(a, b)) as u32
    }
}

#[cfg(target_arch = "x86_64")]
mod imp {
    use std::arch::x86_64 as arch;
    pub use std::arch::x86_64::{__m128 as Single, __m128d as Double};
    macro_rules! binary {
        ($($name:ident $raw:ident $lanes:ident)*) => {$(
            #[inline(always)]
            pub fn $name(a: $lanes, b: $lanes) -> $lanes {
                // SSE2 is part of the target baseline.
                unsafe { arch::$raw(a, b) }
            }
        )*};
    }
    binary! {
        sub4 _mm_sub_ps Single
        mul4 _mm_mul_ps Single
        min4 _mm_min_ps Single
        max4 _mm_max_ps Single
        sub2 _mm_sub_pd Double
        mul2 _mm_mul_pd Double
        min2 _mm_min_pd Double
        max2 _mm_max_pd Double
    }
    #[inline(always)]
    pub fn splat4(v: f32) -> Single {
        unsafe { arch::_mm_set1_ps(v) }
    }
    #[inline(always)]
    pub fn splat2(v: f64) -> Double {
        unsafe { arch::_mm_set1_pd(v) }
    }
    #[inline(always)]
    pub fn load4(v: &[f32; 4]) -> Single {
        // The source holds exactly sixteen bytes, and unaligned loads are allowed.
        unsafe { arch::_mm_loadu_ps(v.as_ptr()) }
    }
    #[inline(always)]
    pub fn store4(v: Single) -> [f32; 4] {
        let mut out = [0.; 4];
        unsafe { arch::_mm_storeu_ps(out.as_mut_ptr(), v) };
        out
    }
    #[inline(always)]
    pub fn store2(v: Double) -> [f64; 2] {
        let mut out = [0.; 2];
        unsafe { arch::_mm_storeu_pd(out.as_mut_ptr(), v) };
        out
    }
    #[inline(always)]
    pub fn widen2(v: &[f32; 2]) -> Double {
        unsafe { arch::_mm_cvtps_pd(arch::_mm_setr_ps(v[0], v[1], 0., 0.)) }
    }
    #[inline(always)]
    pub fn at_most4(a: Single, b: Single) -> u32 {
        unsafe { arch::_mm_movemask_ps(arch::_mm_cmple_ps(a, b)) as u32 }
    }
    #[inline(always)]
    pub fn below2(a: Double, b: Double) -> u32 {
        unsafe { arch::_mm_movemask_pd(arch::_mm_cmplt_pd(a, b)) as u32 }
    }
}

#[cfg(not(any(target_feature = "simd128", target_arch = "x86_64")))]
mod imp {
    use std::array::from_fn;
    pub type Single = [f32; 4];
    pub type Double = [f64; 2];
    macro_rules! binary {
        ($($name:ident $lanes:ident $a:ident $b:ident $value:expr;)*) => {$(
            #[inline(always)]
            pub fn $name(a: $lanes, b: $lanes) -> $lanes {
                from_fn(|i| { let ($a, $b) = (a[i], b[i]); $value })
            }
        )*};
    }
    binary! {
        sub4 Single a b a - b;
        mul4 Single a b a * b;
        min4 Single a b if b < a { b } else { a };
        max4 Single a b if a < b { b } else { a };
        sub2 Double a b a - b;
        mul2 Double a b a * b;
        min2 Double a b if b < a { b } else { a };
        max2 Double a b if a < b { b } else { a };
    }
    pub fn splat4(v: f32) -> Single {
        [v; 4]
    }
    pub fn splat2(v: f64) -> Double {
        [v; 2]
    }
    pub fn load4(v: &[f32; 4]) -> Single {
        *v
    }
    pub fn store4(v: Single) -> [f32; 4] {
        v
    }
    pub fn store2(v: Double) -> [f64; 2] {
        v
    }
    pub fn widen2(v: &[f32; 2]) -> Double {
        v.map(|x| x as f64)
    }
    #[inline(always)]
    pub fn at_most4(a: Single, b: Single) -> u32 {
        (0..4).fold(0, |mask, i| mask | ((a[i] <= b[i]) as u32) << i)
    }
    #[inline(always)]
    pub fn below2(a: Double, b: Double) -> u32 {
        (0..2).fold(0, |mask, i| mask | ((a[i] < b[i]) as u32) << i)
    }
}

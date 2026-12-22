// fdlibm constants and routines.
// exp and log are ported from FreeBSD msun (e_exp.c, e_log.c). Copyright (C) 1993 by Sun Microsystems, Inc.
// All rights reserved. Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy,
// modify, and distribute this software is freely granted, provided that this notice is preserved.
// Copyright (C) 2004 by Sun Microsystems, Inc. All rights reserved.
// Permission to use, copy, modify, and distribute this software is freely granted, provided that
// this notice is preserved.

const P1: f64 = 1.66666666666666019037e-01;
const P2: f64 = -2.77777777770155933842e-03;
const P3: f64 = 6.61375632143793436117e-05;
const P4: f64 = -1.65339022054652515390e-06;
const P5: f64 = 4.13813679705723846039e-08;
const LN2HI: f64 = 6.93147180369123816490e-01;
const LN2LO: f64 = 1.90821492927058770002e-10;
const INVLN2: f64 = 1.44269504088896338700e+00;
const L1: f64 = 5.99999999999994648725e-01;
const L2: f64 = 4.28571428578550184252e-01;
const L3: f64 = 3.33333329818377432918e-01;
const L4: f64 = 2.72728123808534006489e-01;
const L5: f64 = 2.30660745775561754067e-01;
const L6: f64 = 2.06975017800338417784e-01;
// Ported from FreeBSD msun (k_sin.c, k_cos.c, e_rem_pio2.c). Copyright (C) 1993 by Sun Microsystems, Inc.
// All rights reserved. Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy,
// modify, and distribute this software is freely granted, provided that this notice is preserved.
const S1: f64 = -1.66666666666666324348e-01;
const S2: f64 = 8.33333333332248946124e-03;
const S3: f64 = -1.98412698298579493134e-04;
const S4: f64 = 2.75573137070700676789e-06;
const S5: f64 = -2.50507602534068634195e-08;
const S6: f64 = 1.58969099521155010221e-10;
const C1: f64 = 4.16666666666666019037e-02;
const C2: f64 = -1.38888888888741095749e-03;
const C3: f64 = 2.48015872894767294178e-05;
const C4: f64 = -2.75573143513906633035e-07;
const C5: f64 = 2.08757232129817482790e-09;
const C6: f64 = -1.13596475577881948265e-11;
const INVPIO2: f64 = 6.36619772367581382433e-01;
const PIO2_1: f64 = 1.57079632673412561417e+00;
const PIO2_1T: f64 = 6.07710050650619224932e-11;
const PIO2_2: f64 = 6.07710050630396597660e-11;
const PIO2_2T: f64 = 2.02226624879595063154e-21;
const PIO2_3: f64 = 2.02226624871116645580e-21;
const PIO2_3T: f64 = 8.47842766036889956997e-32;
// Preview domains only: finite nonnegative colours and angles, nonpositive bounce exponents.
fn head(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffffffff00000000)
}
fn scale(y: f64, k: f64) -> f64 {
    let two = |n: i32| f64::from_bits(((n + 1023) as u64) << 52);
    if k < -1022. {
        y * two(k as i32 + 1000) * two(-1000)
    } else {
        y * two(k as i32)
    }
}
fn correction(r: f64) -> f64 {
    let t = r * r;
    r - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))))
}
pub fn exp(x: f64) -> f64 {
    if x < -745.1332191019411 {
        return 0.;
    }
    if x.abs() < 3.725290298461914e-9 {
        return 1. + x;
    }
    let k = if x.abs() <= 0.5 * LN2HI {
        0.
    } else if x.abs() < 1.5 * LN2HI {
        -1.
    } else {
        (INVLN2 * x - 0.5).trunc()
    };
    let hi = x - k * LN2HI;
    let lo = k * LN2LO;
    let r = hi - lo;
    let c = correction(r);
    if k == 0. {
        1. - ((r * c) / (c - 2.) - r)
    } else {
        scale(1. - ((lo - r * c / (2. - c)) - hi), k)
    }
}
fn reduced(m: f64, center: f64) -> (f64, f64) {
    let delta = m - center;
    let inverse = 1. / (m + center);
    let s = delta * inverse;
    let sh = head(s);
    let sum = head(m + center);
    let sl = inverse * ((delta - sh * sum) - sh * (m - (sum - center)));
    let z = s * s;
    let r = z * z * (L1 + z * (L2 + z * (L3 + z * (L4 + z * (L5 + z * L6))))) + sl * (sh + s);
    let th = head(3. + sh * sh + r);
    let tl = r - ((th - 3.) - sh * sh);
    let u = sh * th;
    let v = sl * th + tl * s;
    let hi = head(u + v);
    (hi, v - (hi - u))
}
fn split(mut x: f64) -> (f64, f64) {
    let mut n = 0.;
    if x < f64::MIN_POSITIVE {
        x *= 9007199254740992.;
        n = -53.;
    }
    n += (x.to_bits() >> 52) as f64 - 1023.;
    let bits = x.to_bits() & 0xfffffffffffff;
    let halve = bits >> 32 >= 0xbb67a;
    let middle = bits >> 32 > 0x3988e && !halve;
    if halve {
        n += 1.;
    }
    let m = f64::from_bits(
        bits | if halve {
            0x3fe0000000000000
        } else {
            0x3ff0000000000000
        },
    );
    let (ph, pl) = reduced(m, if middle { 1.5 } else { 1. });
    let offset = if middle {
        5.84962487220764160156e-01
    } else {
        0.
    };
    let zh = 9.61796700954437255859e-01 * ph;
    let zl = -7.02846165095275826516e-09 * ph
        + pl * 9.61796693925975554329e-01
        + if middle {
            1.35003920212974897128e-08
        } else {
            0.
        };
    let hi = head(zh + zl + offset + n);
    (hi, zl - (((hi - n) - offset) - zh))
}
// Positive finite inputs only, as in the logarithm step of pow.
pub fn log2(x: f64) -> f64 {
    let (hi, lo) = split(x);
    hi + lo
}
pub fn pow(x: f64, y: f64) -> f64 {
    if x == 0. || x == 1. {
        return x;
    }
    let (a, b) = split(x);
    let hi = head(y) * a;
    let lo = (y - head(y)) * a + y * b;
    let total = hi + lo;
    if total < -1075. || (total == -1075. && lo <= total - hi) {
        return 0.;
    }
    let n = round(total);
    let remainder = hi - n;
    let t = head(remainder + lo);
    let u = t * 6.93147182464599609375e-01;
    let v = (lo - (t - remainder)) * 6.93147180559945286227e-01 - t * 1.90465429995776804525e-09;
    let z = u + v;
    let w = v - (z - u);
    let c = correction(z);
    let r = z * c / (c - 2.) - (w + z * w);
    scale(1. - (r - z), n)
}
pub fn round(x: f64) -> f64 {
    let a = x.floor();
    if x - a >= 0.5 {
        a + 1.
    } else {
        a
    }
}
fn reduce(x: f64) -> (i32, f64, f64) {
    let q = round(x * INVPIO2);
    let mut r = x - q * PIO2_1;
    let mut w = q * PIO2_1T;
    let exponent = |v: f64| ((v.to_bits() >> 52) & 2047) as i32;
    for (limit, h, l) in [(16, PIO2_2, PIO2_2T), (49, PIO2_3, PIO2_3T)] {
        if exponent(x) - exponent(r - w) <= limit {
            break;
        }
        let t = r;
        w = q * h;
        r = t - w;
        w = q * l - ((t - r) - w);
    }
    (q as i32 % 4, r - w, (r - (r - w)) - w)
}
pub fn trig(angle: f64) -> (f64, f64) {
    let small = angle <= std::f64::consts::FRAC_PI_4;
    let (n, x, y) = if small { (0, angle, 0.) } else { reduce(angle) };
    let z = x * x;
    let w = z * z;
    let r = S2 + z * (S3 + z * S4) + z * w * (S5 + z * S6);
    let v = z * x;
    let s = if small {
        x + v * (S1 + z * r)
    } else {
        x - ((z * (0.5 * y - v * r) - y) - v * S1)
    };
    let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
    let hz = 0.5 * z;
    let u = 1. - hz;
    let c = u + (((1. - u) - hz) + (z * r - x * y));
    match n {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

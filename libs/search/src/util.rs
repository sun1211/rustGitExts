//! Small string helpers that reproduce JavaScript's string semantics where `$SRC` behaviour depends on them
//! (UTF-16 lengths and ordering, the `\s` class, `String.prototype.trim`).

use std::cmp::Ordering;

/// JS `\s`: tab, VT, FF, space, NBSP, U+FEFF, line terminators and the Unicode space separators (not U+0085).
pub fn is_js_space(c: char) -> bool {
    matches!(c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}'
        | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// JS `String.prototype.trim` (strips the same set as `\s`).
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// JS `string.length`: the number of UTF-16 code units.
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// JS string comparison (`a < b`): by UTF-16 code unit, which differs from Rust's byte order only for characters
/// above U+FFFF compared with U+E000..U+FFFF.
pub fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `text.slice(0, max_units)`. When the cut would split a surrogate pair the half pair is dropped: a Rust `String`
/// cannot hold a lone surrogate (deviation: `$SRC` keeps it, and it only ever acts as a separator).
pub fn truncate_utf16(text: &str, max_units: usize) -> &str {
    let mut units = 0;
    for (index, c) in text.char_indices() {
        let next = units + c.len_utf16();
        if next > max_units {
            return &text[..index];
        }
        units = next;
    }
    text
}

/// `Math.log` as V8 computes it (fdlibm `__ieee754_log`), so BM25 scores and embedding weights are bit-identical on
/// every platform instead of following the C library's `log`. Positive finite `x` is the only input the search uses;
/// the special cases follow fdlibm anyway.
// The fdlibm constants are quoted with their full published digits so they can be checked against the C source.
#[allow(clippy::excessive_precision)]
pub fn js_log(x: f64) -> f64 {
    const LN2_HI: f64 = 6.931_471_803_691_238_164_90e-01;
    const LN2_LO: f64 = 1.908_214_929_270_587_700_02e-10;
    const TWO54: f64 = 1.801_439_850_948_198_4e16;
    const LG1: f64 = 6.666_666_666_666_735_130e-01;
    const LG2: f64 = 3.999_999_999_940_941_908e-01;
    const LG3: f64 = 2.857_142_874_366_239_149e-01;
    const LG4: f64 = 2.222_219_843_214_978_396e-01;
    const LG5: f64 = 1.818_357_216_161_805_012e-01;
    const LG6: f64 = 1.531_383_769_920_937_332e-01;
    const LG7: f64 = 1.479_819_860_511_658_591e-01;

    // 1. Split the bits: `hx` is the signed high word, `lx` the low word.
    let mut x = x;
    let mut bits = x.to_bits();
    let mut hx = (bits >> 32) as u32 as i32;
    let lx = bits as u32;
    let mut k: i32 = 0;
    // 2. Zero, negative and subnormal inputs.
    if hx < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 {
            return f64::NEG_INFINITY;
        }
        if hx < 0 {
            return f64::NAN;
        }
        k -= 54;
        x *= TWO54;
        bits = x.to_bits();
        hx = (bits >> 32) as u32 as i32;
    }
    // 3. Infinity and NaN pass through.
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000f_ffff;
    let i = (hx + 0x95f64) & 0x10_0000;
    // 4. Normalise x into [sqrt(2)/2, sqrt(2)] by rewriting the exponent bits.
    let high = (hx | (i ^ 0x3ff0_0000)) as u32;
    x = f64::from_bits((u64::from(high) << 32) | (x.to_bits() & 0xffff_ffff));
    k += i >> 20;
    let f = x - 1.0;
    // 5. |f| < 2^-20: a short series.
    if (0x000f_ffff & (2 + hx)) < 3 {
        if f == 0.0 {
            if k == 0 {
                return 0.0;
            }
            let dk = f64::from(k);
            return dk * LN2_HI + dk * LN2_LO;
        }
        let r = f * f * (0.5 - 0.333_333_333_333_333_33 * f);
        if k == 0 {
            return f - r;
        }
        let dk = f64::from(k);
        return dk * LN2_HI - ((r - dk * LN2_LO) - f);
    }
    // 6. The general case.
    let s = f / (2.0 + f);
    let dk = f64::from(k);
    let z = s * s;
    let mut i = hx - 0x6147a;
    let w = z * z;
    let j = 0x6b851 - hx;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (hfsq - s * (hfsq + r))
        } else {
            dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f)
        }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f)
    }
}

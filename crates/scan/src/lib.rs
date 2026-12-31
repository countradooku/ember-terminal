//! Ember's control-byte scanner. Each 1 bit identifies a C0 byte or 0xc2,
//! the only UTF-8 lead byte capable of introducing a C1 control.
//! Complete, fixed-size chunks only. The caller handles remaining bytes.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(target_arch = "aarch64")]
use std::arch::aarch64::*;
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

#[inline]
pub fn scan(bytes: &[u8], mut hit: impl FnMut(usize, u64)) -> usize {
    if bytes.len() < 16 {
        return 0;
    }
    #[cfg(target_arch = "x86_64")]
    {
        let mut i = 0;
        // SAFETY: every optional instruction set is checked before use.
        // SSE2 is a baseline feature of the Linux x86-64 ABI.
        unsafe {
            if bytes.len() < 160 {
                return blocks128(bytes, 0, &mut hit);
            }
            if bytes.len() >= 32
                && is_x86_feature_detected!("avx512f")
                && is_x86_feature_detected!("avx512bw")
            {
                i = blocks512(bytes, &mut hit);
                if bytes.len() - i >= 32 && is_x86_feature_detected!("avx512vl") {
                    i = blocks_vl(bytes, i, &mut hit);
                }
            }
            if bytes.len() - i >= 32 && is_x86_feature_detected!("avx2") {
                i = blocks256(bytes, i, &mut hit);
            }
            blocks128(bytes, i, &mut hit)
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("neon") {
            // SAFETY: NEON availability checked above.
            unsafe { blocks_neon(bytes, &mut hit) }
        } else {
            0
        }
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = &mut hit;
        0
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,avx512bw")]
unsafe fn blocks512(bytes: &[u8], hit: &mut impl FnMut(usize, u64)) -> usize {
    let mut i = 0;
    for block in bytes.as_chunks::<64>().0 {
        // SAFETY: block is exactly 64 readable bytes. No alignment required.
        let v = unsafe { _mm512_loadu_si512(block.as_ptr().cast()) };
        let m = _mm512_cmplt_epu8_mask(v, _mm512_set1_epi8(32))
            | _mm512_cmpeq_epu8_mask(v, _mm512_set1_epi8(-62));
        if m != 0 {
            hit(i, m)
        }
        i += 64;
    }
    i
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,avx512bw,avx512vl")]
unsafe fn blocks_vl(bytes: &[u8], mut i: usize, hit: &mut impl FnMut(usize, u64)) -> usize {
    for block in bytes[i..].as_chunks::<32>().0 {
        // SAFETY: the unaligned load covers this 32-byte array exactly.
        let v = unsafe { _mm256_loadu_si256(block.as_ptr().cast()) };
        let m = _mm256_cmplt_epu8_mask(v, _mm256_set1_epi8(32))
            | _mm256_cmpeq_epu8_mask(v, _mm256_set1_epi8(-62));
        if m != 0 {
            hit(i, m.into())
        }
        i += 32;
    }
    i
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn blocks256(bytes: &[u8], mut i: usize, hit: &mut impl FnMut(usize, u64)) -> usize {
    for block in bytes[i..].as_chunks::<32>().0 {
        // SAFETY: the unaligned load covers this 32-byte array exactly.
        let v = unsafe { _mm256_loadu_si256(block.as_ptr().cast()) };
        let c0 = _mm256_cmpeq_epi8(
            _mm256_and_si256(v, _mm256_set1_epi8(-32)),
            _mm256_setzero_si256(),
        );
        let c1 = _mm256_cmpeq_epi8(v, _mm256_set1_epi8(-62));
        let m = _mm256_movemask_epi8(_mm256_or_si256(c0, c1)) as u32;
        if m != 0 {
            hit(i, m.into())
        }
        i += 32;
    }
    i
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "sse2")]
unsafe fn blocks128(bytes: &[u8], mut i: usize, hit: &mut impl FnMut(usize, u64)) -> usize {
    for block in bytes[i..].as_chunks::<16>().0 {
        // SAFETY: the unaligned load covers this 16-byte array exactly.
        let v = unsafe { _mm_loadu_si128(block.as_ptr().cast()) };
        let c0 = _mm_cmpeq_epi8(_mm_and_si128(v, _mm_set1_epi8(-32)), _mm_setzero_si128());
        let c1 = _mm_cmpeq_epi8(v, _mm_set1_epi8(-62));
        let m = _mm_movemask_epi8(_mm_or_si128(c0, c1));
        if m != 0 {
            hit(i, m as u64)
        }
        i += 16;
    }
    i
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn blocks_neon(bytes: &[u8], hit: &mut impl FnMut(usize, u64)) -> usize {
    const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    // SAFETY: the constant contains all 16 bytes.
    let weights = unsafe { vld1q_u8(WEIGHTS.as_ptr()) };
    let mut i = 0;
    for block in bytes.as_chunks::<16>().0 {
        // SAFETY: block is exactly 16 readable bytes.
        let v = unsafe { vld1q_u8(block.as_ptr()) };
        let lanes = vorrq_u8(vcltq_u8(v, vdupq_n_u8(32)), vceqq_u8(v, vdupq_n_u8(0xc2)));
        if vmaxvq_u8(lanes) != 0 {
            let bits = vandq_u8(lanes, weights);
            let low = vaddv_u8(vget_low_u8(bits)) as u64;
            let high = vaddv_u8(vget_high_u8(bits)) as u64;
            hit(i, low | (high << 8));
        }
        i += 16;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(width: usize, mut run: impl FnMut(&[u8], &mut dyn FnMut(usize, u64)) -> usize) {
        let data: Vec<_> = (0..1024).map(|i| (i * 197 + 19) as u8).collect();
        for start in 0..64 {
            for n in (0..=133).chain([254, 255, 256, 257, 511, 639]) {
                let bytes = &data[start..start + n];
                let mut actual = vec![];
                let end = run(bytes, &mut |i, mut mask| {
                    while mask != 0 {
                        actual.push(i + mask.trailing_zeros() as usize);
                        mask &= mask - 1;
                    }
                });
                assert_eq!(end, n / width * width);
                let reference: Vec<_> = (0..end)
                    .filter(|&j| bytes[j] < 32 || bytes[j] == 194)
                    .collect();
                assert_eq!(actual, reference);
            }
        }
    }
    #[test]
    fn dispatch() {
        verify(16, |b, f| scan(b, f))
    }
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn x86_variants() {
        // SAFETY: the same CPU checks used by scan.
        unsafe {
            verify(16, |b, mut f| blocks128(b, 0, &mut f));
            if is_x86_feature_detected!("avx2") {
                verify(32, |b, mut f| blocks256(b, 0, &mut f))
            }
            if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512bw") {
                verify(64, |b, mut f| blocks512(b, &mut f));
                if is_x86_feature_detected!("avx512vl") {
                    verify(32, |b, mut f| blocks_vl(b, 0, &mut f))
                }
            }
        }
    }
    #[cfg(target_arch = "aarch64")]
    #[test]
    fn arm_neon() {
        assert!(std::arch::is_aarch64_feature_detected!("neon"));
        // SAFETY: NEON availability asserted above.
        verify(16, |b, mut f| unsafe { blocks_neon(b, &mut f) })
    }
}

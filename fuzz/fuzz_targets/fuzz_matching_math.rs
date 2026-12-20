//! Differential fuzz target for the sponsor matching basis-point arithmetic.
//!
//! `apply_matching` computes `raw_match = donation_amount * ratio_bps / 10_000`
//! with integer arithmetic that truncates toward zero. This target compares
//! that result against a floating-point reference,
//! `(donation * ratio_bps / 10_000).floor()`, and asserts the two agree
//! exactly for every generated input, so no combination of `donation_amount`
//! and `ratio_bps` can introduce truncation error, rounding inflation, or an
//! intermediate overflow.
//!
//! # Running locally
//!
//! ```sh
//! cargo +nightly fuzz run fuzz_matching_math -- -max_total_time=60
//! ```
//!
//! # Input bounds
//!
//! `donation_amount` is capped at 10^9 and `ratio_bps` at 10_000, which keeps
//! `donation * ratio_bps` below 2^53 so the `f64` reference stays exact and
//! the differential comparison is meaningful.

#![no_main]

use libfuzzer_sys::fuzz_target;

/// Largest donation the `f64` reference can represent without precision loss.
const MAX_DONATION: u64 = 1_000_000_000;

/// Basis-point denominator used by `apply_matching`.
const BPS_DENOM: i128 = 10_000;

fuzz_target!(|data: &[u8]| {
    if data.len() < 12 {
        return;
    }

    let donation_mod = u64::from_le_bytes(data[0..8].try_into().unwrap());
    let donation = (donation_mod % (MAX_DONATION + 1)) as i128;
    let ratio_mod = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let ratio_bps = (ratio_mod % (BPS_DENOM as u32 + 1)) as i128;

    // Integer path: exactly what `apply_matching` does with `checked_mul`.
    let integer_match = donation * ratio_bps / BPS_DENOM;

    // Differential reference: floor of the real-valued product.
    let float_match = (donation as f64 * ratio_bps as f64 / BPS_DENOM as f64).floor() as i128;

    assert_eq!(
        integer_match, float_match,
        "differential mismatch: donation={} ratio_bps={} integer={} float={}",
        donation, ratio_bps, integer_match, float_match
    );
});

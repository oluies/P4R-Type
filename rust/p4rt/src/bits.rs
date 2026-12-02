//! `bit<W>` values, with the width in the type.
//!
//! This is the part of the p4info the Scala side deliberately drops: `typegen`
//! reads `matchType` and never `bitwidth` (ARCHITECTURE.md "The limits of the
//! encoding"). The hole it leaves is an over-large *value* — `bytes(2, 88)` is
//! 600, which does not fit `bit<9>`, and canonicalising cannot shrink it. For
//! QuackMPP that is the one that matters: a bucket id overflowing `bit<16>` is
//! a silent misroute, not a crash.
//!
//! Here the width is a const parameter, so a literal that does not fit is a
//! compile error and a computed value must be checked before it exists.

use crate::canonical;

/// Forces the width check into a const context.
///
/// Without this indirection the `assert!` in [`Bits::lit`] is evaluated at
/// *runtime* — a `const fn` only folds at compile time when it is called in a
/// const context, so an out-of-range literal would compile and panic later.
/// Referencing an associated const makes the check fire at monomorphisation.
struct Fits<const W: u32, const V: u128>;

impl<const W: u32, const V: u128> Fits<W, V> {
    const CHECK: () = assert!(
        W >= 128 || V >> W == 0,
        "literal does not fit this field's bit<W>"
    );
}

/// A `bit<W>` value, stored as P4Runtime canonical bytes.
///
/// Bytes rather than an integer because P4 fields are not bounded by 64 bits —
/// an IPv6 address is `bit<128>` — and the wire format is `bytes` anyway. The
/// width is still enforced on every constructor.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Bits<const W: u32>(Vec<u8>);

impl<const W: u32> Bits<W> {
    /// The field's declared width in bits.
    pub const WIDTH: u32 = W;

    /// From a literal, checked at compile time.
    ///
    /// `Bits::<9>::lit::<600>()` does not compile.
    pub fn lit<const V: u128>() -> Self {
        let () = Fits::<W, V>::CHECK;
        Self(canonical(&V.to_be_bytes()))
    }

    /// From a runtime integer, checked against `W`.
    pub fn new(v: u128) -> Option<Self> {
        if W < 128 && v >> W != 0 {
            return None;
        }
        Some(Self(canonical(&v.to_be_bytes())))
    }

    /// From raw bytes, canonicalised then checked against `W`.
    ///
    /// Checked on the *value*, not the byte length: a `bit<16>` field may
    /// legitimately arrive as `0x00,0x63`, which canonicalises to `0x63`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let c = canonical(bytes);
        if bits_needed(&c) > W {
            return None;
        }
        Some(Self(c))
    }

    /// The canonical bytes, as they go on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The value as an integer, or `None` if it is wider than 128 bits.
    pub fn to_u128(&self) -> Option<u128> {
        if self.0.len() > 16 {
            return None;
        }
        Some(
            self.0
                .iter()
                .fold(0u128, |acc, b| (acc << 8) | u128::from(*b)),
        )
    }
}

/// How many bits the canonical encoding actually needs.
fn bits_needed(canon: &[u8]) -> u32 {
    match canon.iter().position(|b| *b != 0) {
        // All zero: the spec defines zero as needing one bit.
        None => 1,
        Some(first) => {
            let rest = (canon.len() - first - 1) as u32 * 8;
            rest + (8 - canon[first].leading_zeros())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_within_width_is_canonical() {
        assert_eq!(Bits::<16>::lit::<7>().as_bytes(), &[7]);
        assert_eq!(Bits::<16>::lit::<0>().as_bytes(), &[0]);
        assert_eq!(Bits::<16>::lit::<600>().as_bytes(), &[2, 88]);
    }

    #[test]
    fn runtime_value_too_wide_is_rejected() {
        // The exact case ARCHITECTURE.md calls out: 600 does not fit bit<9>.
        assert!(Bits::<9>::new(600).is_none());
        assert!(Bits::<9>::new(511).is_some());
        assert!(Bits::<16>::new(65_535).is_some());
        assert!(Bits::<16>::new(65_536).is_none());
    }

    #[test]
    fn from_bytes_judges_the_value_not_the_length() {
        // A long-but-small encoding is fine; it canonicalises first.
        assert_eq!(
            Bits::<16>::from_bytes(&[0, 0, 0, 99]).unwrap().as_bytes(),
            &[99]
        );
        // A value that genuinely overflows is not.
        assert!(Bits::<9>::from_bytes(&[2, 88]).is_none());
    }

    #[test]
    fn width_128_accepts_everything() {
        assert!(Bits::<128>::new(u128::MAX).is_some());
    }

    #[test]
    fn bits_needed_counts_value_bits() {
        assert_eq!(bits_needed(&[0]), 1);
        assert_eq!(bits_needed(&[1]), 1);
        assert_eq!(bits_needed(&[255]), 8);
        assert_eq!(bits_needed(&[1, 0]), 9);
        assert_eq!(bits_needed(&[2, 88]), 10);
    }

    #[test]
    fn roundtrips_through_u128() {
        assert_eq!(
            Bits::<32>::new(3_232_235_777).unwrap().to_u128(),
            Some(3_232_235_777)
        );
    }
}

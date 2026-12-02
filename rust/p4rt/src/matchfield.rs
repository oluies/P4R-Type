//! The five P4Runtime match kinds.
//!
//! Unlike the Scala side these constructors are public, and that is not a
//! relaxation. There, `Exact` and friends wrap a bare `ByteString`, so the
//! companions had to be private to guarantee every value was canonical from
//! the moment it existed. Here they wrap [`Bits`], which cannot be constructed
//! non-canonical or over-width, so the invariant lives one level down and there
//! is nothing for a private constructor to protect.
//!
//! Canonicalisation therefore happens in exactly one place, for the same reason
//! the Scala side removed its second pass: a belt-and-braces normalisation on
//! the way to the wire would let every wire test pass while the API-level
//! invariant was broken.

use crate::bits::Bits;
use crate::proto::p4::v1::{FieldMatch, field_match};

/// Why a protobuf entity could not be read back as a typed one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The entity named a table id this type does not describe.
    WrongTable { expected: u32, found: u32 },
    /// The entity named an action id the table does not permit.
    UnknownAction { table: &'static str, action_id: u32 },
    /// A match field required by the table was absent.
    MissingField { table: &'static str, field_id: u32 },
    /// A match field was present but carried a different kind than the p4info
    /// declares (a `ternary` where the table wants `exact`, say).
    WrongMatchKind {
        field_id: u32,
        expected: &'static str,
    },
    /// An action parameter required by the action was absent.
    MissingParam { action: &'static str, param_id: u32 },
    /// A value arrived that does not fit the field's declared `bit<W>`.
    ///
    /// Reachable from a switch, not only from a caller: nothing stops a target
    /// returning a wider value than the p4info declares.
    WidthOverflow { field_id: u32, width: u32 },
    /// The entity carried no action at all where one is required.
    MissingAction { table: &'static str },
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongTable { expected, found } => {
                write!(f, "entity is for table id {found}, expected {expected}")
            }
            Self::UnknownAction { table, action_id } => {
                write!(f, "table {table} does not permit action id {action_id}")
            }
            Self::MissingField { table, field_id } => write!(
                f,
                "table {table} requires match field id {field_id}, which is absent"
            ),
            Self::WrongMatchKind { field_id, expected } => {
                write!(f, "match field id {field_id} is not a {expected} match")
            }
            Self::MissingParam { action, param_id } => write!(
                f,
                "action {action} requires param id {param_id}, which is absent"
            ),
            Self::WidthOverflow { field_id, width } => write!(
                f,
                "value for match field id {field_id} does not fit bit<{width}>"
            ),
            Self::MissingAction { table } => {
                write!(f, "entity for table {table} carries no action")
            }
        }
    }
}

impl core::error::Error for DecodeError {}

/// An exact match. Mandatory: the spec requires every exact field of a table to
/// be present in an entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Exact<T>(pub T);

/// A longest-prefix match.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Lpm<T> {
    pub value: T,
    /// In bits.
    pub prefix_len: i32,
}

/// A range match, inclusive at both ends.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RangeMatch<T> {
    pub low: T,
    pub high: T,
}

/// A ternary match.
///
/// An all-zero mask means "don't care", which the spec says to express by
/// omitting the field entirely rather than by sending a zero mask — so model an
/// absent ternary field as `None`, not as a zero mask.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ternary<T> {
    pub value: T,
    pub mask: T,
}

/// An optional match (the `optional` match kind, not an absent field).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OptionalMatch<T>(pub T);

/// Conversion between a typed match field and its protobuf form.
pub trait MatchFieldCodec: Sized {
    /// The match kind's spec name, for error messages.
    const KIND: &'static str;
    fn to_field_match(&self, field_id: u32) -> FieldMatch;
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError>;
}

/// Reads the width-checked value out of a protobuf byte string.
///
/// The field *name* is not known at this layer, so the error carries the id the
/// p4info assigned; the generated key is what maps that back to a name.
fn decode_bits<const W: u32>(bytes: &[u8], field_id: u32) -> Result<Bits<W>, DecodeError> {
    Bits::<W>::from_bytes(bytes).ok_or(DecodeError::WidthOverflow { field_id, width: W })
}

impl<const W: u32> MatchFieldCodec for Exact<Bits<W>> {
    const KIND: &'static str = "exact";
    fn to_field_match(&self, field_id: u32) -> FieldMatch {
        FieldMatch {
            field_id,
            field_match_type: Some(field_match::FieldMatchType::Exact(field_match::Exact {
                value: self.0.as_bytes().to_vec(),
            })),
        }
    }
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError> {
        match &fm.field_match_type {
            Some(field_match::FieldMatchType::Exact(e)) => {
                Ok(Exact(decode_bits::<W>(&e.value, fm.field_id)?))
            }
            _ => Err(DecodeError::WrongMatchKind {
                field_id: fm.field_id,
                expected: "exact",
            }),
        }
    }
}

impl<const W: u32> MatchFieldCodec for Lpm<Bits<W>> {
    const KIND: &'static str = "lpm";
    fn to_field_match(&self, field_id: u32) -> FieldMatch {
        FieldMatch {
            field_id,
            field_match_type: Some(field_match::FieldMatchType::Lpm(field_match::Lpm {
                value: self.value.as_bytes().to_vec(),
                prefix_len: self.prefix_len,
            })),
        }
    }
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError> {
        match &fm.field_match_type {
            Some(field_match::FieldMatchType::Lpm(l)) => Ok(Lpm {
                value: decode_bits::<W>(&l.value, fm.field_id)?,
                prefix_len: l.prefix_len,
            }),
            _ => Err(DecodeError::WrongMatchKind {
                field_id: fm.field_id,
                expected: "lpm",
            }),
        }
    }
}

impl<const W: u32> MatchFieldCodec for RangeMatch<Bits<W>> {
    const KIND: &'static str = "range";
    fn to_field_match(&self, field_id: u32) -> FieldMatch {
        FieldMatch {
            field_id,
            field_match_type: Some(field_match::FieldMatchType::Range(field_match::Range {
                low: self.low.as_bytes().to_vec(),
                high: self.high.as_bytes().to_vec(),
            })),
        }
    }
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError> {
        match &fm.field_match_type {
            Some(field_match::FieldMatchType::Range(r)) => Ok(RangeMatch {
                low: decode_bits::<W>(&r.low, fm.field_id)?,
                high: decode_bits::<W>(&r.high, fm.field_id)?,
            }),
            _ => Err(DecodeError::WrongMatchKind {
                field_id: fm.field_id,
                expected: "range",
            }),
        }
    }
}

impl<const W: u32> MatchFieldCodec for Ternary<Bits<W>> {
    const KIND: &'static str = "ternary";
    fn to_field_match(&self, field_id: u32) -> FieldMatch {
        FieldMatch {
            field_id,
            field_match_type: Some(field_match::FieldMatchType::Ternary(field_match::Ternary {
                value: self.value.as_bytes().to_vec(),
                mask: self.mask.as_bytes().to_vec(),
            })),
        }
    }
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError> {
        match &fm.field_match_type {
            Some(field_match::FieldMatchType::Ternary(t)) => Ok(Ternary {
                value: decode_bits::<W>(&t.value, fm.field_id)?,
                mask: decode_bits::<W>(&t.mask, fm.field_id)?,
            }),
            _ => Err(DecodeError::WrongMatchKind {
                field_id: fm.field_id,
                expected: "ternary",
            }),
        }
    }
}

impl<const W: u32> MatchFieldCodec for OptionalMatch<Bits<W>> {
    const KIND: &'static str = "optional";
    fn to_field_match(&self, field_id: u32) -> FieldMatch {
        FieldMatch {
            field_id,
            field_match_type: Some(field_match::FieldMatchType::Optional(
                field_match::Optional {
                    value: self.0.as_bytes().to_vec(),
                },
            )),
        }
    }
    fn from_field_match(fm: &FieldMatch) -> Result<Self, DecodeError> {
        match &fm.field_match_type {
            Some(field_match::FieldMatchType::Optional(o)) => {
                Ok(OptionalMatch(decode_bits::<W>(&o.value, fm.field_id)?))
            }
            _ => Err(DecodeError::WrongMatchKind {
                field_id: fm.field_id,
                expected: "optional",
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_roundtrips() {
        let e = Exact(Bits::<16>::lit::<99>());
        let fm = e.to_field_match(1);
        assert_eq!(fm.field_id, 1);
        assert_eq!(Exact::<Bits<16>>::from_field_match(&fm).unwrap(), e);
    }

    #[test]
    fn non_canonical_wire_value_reads_back_equal() {
        // Read-write symmetry at the API level: a switch may send 0x00,0x63.
        let fm = FieldMatch {
            field_id: 1,
            field_match_type: Some(field_match::FieldMatchType::Exact(field_match::Exact {
                value: vec![0, 99],
            })),
        };
        let decoded = Exact::<Bits<16>>::from_field_match(&fm).unwrap();
        assert_eq!(decoded, Exact(Bits::<16>::lit::<99>()));
    }

    #[test]
    fn wrong_match_kind_is_an_error() {
        let t = Ternary {
            value: Bits::<16>::lit::<1>(),
            mask: Bits::<16>::lit::<1>(),
        };
        let fm = t.to_field_match(4);
        assert_eq!(
            Exact::<Bits<16>>::from_field_match(&fm),
            Err(DecodeError::WrongMatchKind {
                field_id: 4,
                expected: "exact"
            })
        );
    }

    #[test]
    fn over_width_wire_value_is_rejected() {
        // A switch returning 600 for a bit<9> field must not decode silently.
        let fm = FieldMatch {
            field_id: 2,
            field_match_type: Some(field_match::FieldMatchType::Exact(field_match::Exact {
                value: vec![2, 88],
            })),
        };
        assert!(matches!(
            Exact::<Bits<9>>::from_field_match(&fm),
            Err(DecodeError::WidthOverflow { .. })
        ));
    }

    #[test]
    fn lpm_and_range_roundtrip() {
        let l = Lpm {
            value: Bits::<32>::lit::<0xC0A8_0100>(),
            prefix_len: 24,
        };
        assert_eq!(
            Lpm::<Bits<32>>::from_field_match(&l.to_field_match(3)).unwrap(),
            l
        );
        let r = RangeMatch {
            low: Bits::<16>::lit::<10>(),
            high: Bits::<16>::lit::<20>(),
        };
        assert_eq!(
            RangeMatch::<Bits<16>>::from_field_match(&r.to_field_match(5)).unwrap(),
            r
        );
    }
}

//! Typed P4Runtime control plane for Rust.
//!
//! A p4info becomes Rust types, so a dataplane change that renames a match
//! field breaks the controller at compile time rather than at 3am. This is the
//! Rust half of [P4R-Type](https://github.com/oluies/P4R-Type); `rust/README.md`
//! explains why the encoding is not a transliteration of the Scala one.

/// Generated P4Runtime bindings.
///
/// One `include!` of prost's own module tree rather than an `include_proto!`
/// per package: the generated `p4.v1` code refers to `p4.config.v1` and
/// `google.rpc` by relative path, so the nesting has to match the proto
/// packages exactly, and letting prost emit that nesting is less brittle than
/// reproducing it by hand.
// Nothing in here is ours, and its exact text depends on the host's protoc:
// prost renders the .proto comments into rustdoc, so which lints fire varies
// with the protobuf compiler version. A developer on protoc 36 and CI on
// Ubuntu's protoc 3.21 therefore disagree about the warnings in this module,
// and `-D warnings` turns that disagreement into a red build that cannot be
// reproduced or fixed locally. Generated code from an external compiler must
// not gate CI, so the whole module is exempt rather than one lint at a time.
#[allow(warnings)]
pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/p4rt_protos.rs"));
}

pub mod bits;
#[cfg(feature = "client")]
pub mod client;
pub mod matchfield;
pub mod table;

pub use bits::Bits;
#[cfg(feature = "client")]
pub use client::{Chan, ClientError};
pub use matchfield::{
    DecodeError, Exact, Lpm, MatchFieldCodec, OptionalMatch, RangeMatch, Ternary,
};
pub use table::{
    FromPriority, NoPriority, Priority, PriorityArg, Table, TableActions, TableEntry, TableKey,
    TableQuery,
};

/// Converts a binary string to P4Runtime's canonical representation: the
/// shortest string that fits the encoded integer value.
///
/// A P4 integer has many valid `bytes` encodings — `0x00,0x63` and `0x63` are
/// both a valid `bit<16>` 99, and a receiver must accept either. Only the
/// shortest has **read-write symmetry**: servers reply with the canonical form,
/// so a client that writes a longer encoding reads back something different
/// from what it wrote.
///
/// Zero encodes as a single `0x00`, not the empty string: the spec defines zero
/// as needing one bit, hence one byte, and says a server always rejects a
/// zero-length string. An empty input therefore maps to `0x00` rather than back
/// to itself, so this never emits the encoding the spec says is always
/// rejected.
///
/// Unsigned only, which is all this is used for — P4Runtime v1 excludes
/// `int<W>` from table key fields and action parameters, so there is no sign
/// extension to undo.
///
/// Applied in exactly one place: [`Bits`] construction. See `matchfield` for
/// why there is no second pass on the way to the wire.
pub fn canonical(v: &[u8]) -> Vec<u8> {
    if v.is_empty() {
        return vec![0];
    }
    let mut i = 0;
    while i < v.len() - 1 && v[i] == 0 {
        i += 1;
    }
    v[i..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::canonical;

    #[test]
    fn strips_leading_zeros() {
        assert_eq!(canonical(&[0, 99]), vec![99]);
        assert_eq!(canonical(&[0, 0, 0, 99]), vec![99]);
        assert_eq!(canonical(&[99]), vec![99]);
        assert_eq!(canonical(&[2, 88]), vec![2, 88]);
    }

    #[test]
    fn zero_is_one_byte_never_empty() {
        // The spec says a zero-length string is always rejected, so neither an
        // all-zero value nor an empty input may produce one.
        assert_eq!(canonical(&[0]), vec![0]);
        assert_eq!(canonical(&[0, 0, 0]), vec![0]);
        assert_eq!(canonical(&[]), vec![0]);
    }

    #[test]
    fn leaves_already_canonical_untouched() {
        for v in [vec![1], vec![255, 0], vec![1, 2, 3, 4]] {
            assert_eq!(canonical(&v), v);
        }
    }
}

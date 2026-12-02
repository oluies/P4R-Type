//! Types generated from the p4info fixtures the Scala tests also use.
//!
//! Regenerate with `cargo run -p p4rt-typegen -- <fixture> <target>`; the drift
//! test in `p4rt/tests/drift.rs` fails when these and the p4info disagree.

/// From `P4R-Type/src/test/resources/quackmpp_exchange.p4info.json`.
///
/// One exact field, three actions — the table QuackMPP spec 003 is about.
pub mod quackmpp {
    include!("generated/quackmpp.rs");
}

/// From `P4R-Type/src/test/resources/matchkinds.p4info.json`.
///
/// Five match fields covering every match kind. The shape that broke the Scala
/// implementation at three-or-more fields (ARCHITECTURE.md §4).
pub mod matchkinds {
    include!("generated/matchkinds.rs");
}

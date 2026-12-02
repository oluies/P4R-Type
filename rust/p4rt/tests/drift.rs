//! The checked-in generated code must still be what the generator produces.
//!
//! The Scala side has `TypegenDrift` for the same reason: generated code that
//! is committed stops matching its input the moment either changes, and a stale
//! copy compiles perfectly well while describing a dataplane that no longer
//! exists.
//!
//! Both fixtures are read from the Scala test resources rather than copied, so
//! the two languages cannot drift apart from each other either.

const QUACKMPP_P4INFO: &str =
    include_str!("../../../P4R-Type/src/test/resources/quackmpp_exchange.p4info.json");
const MATCHKINDS_P4INFO: &str =
    include_str!("../../../P4R-Type/src/test/resources/matchkinds.p4info.json");

const QUACKMPP_RS: &str = include_str!("../../p4rt-fixtures/src/generated/quackmpp.rs");
const MATCHKINDS_RS: &str = include_str!("../../p4rt-fixtures/src/generated/matchkinds.rs");

fn assert_no_drift(fixture: &str, p4info: &str, committed: &str, out_path: &str) {
    let regenerated = p4rt_typegen::generate(p4info)
        .unwrap_or_else(|e| panic!("{fixture} no longer generates: {e}"));
    assert_eq!(
        regenerated, committed,
        "generated code for {fixture} is stale.\n\
         Regenerate it:\n  cargo run -p p4rt-typegen -- \
         P4R-Type/src/test/resources/{fixture} {out_path}"
    );
}

#[test]
fn quackmpp_generated_code_is_current() {
    assert_no_drift(
        "quackmpp_exchange.p4info.json",
        QUACKMPP_P4INFO,
        QUACKMPP_RS,
        "rust/p4rt-fixtures/src/generated/quackmpp.rs",
    );
}

#[test]
fn matchkinds_generated_code_is_current() {
    assert_no_drift(
        "matchkinds.p4info.json",
        MATCHKINDS_P4INFO,
        MATCHKINDS_RS,
        "rust/p4rt-fixtures/src/generated/matchkinds.rs",
    );
}

#[test]
fn a_p4info_with_no_tables_generates_without_failing() {
    // The Scala side has TypegenEmptyTablesSuite for this; an empty p4info is
    // what a controller-only build produces, and it must not be an error.
    let out = p4rt_typegen::generate("{}").expect("an empty p4info is valid");
    assert!(out.contains("@generated"), "still emits a header");
    assert!(!out.contains("pub mod "), "but no table modules");
}

#[test]
fn a_p4info_missing_a_bitwidth_is_rejected_by_name() {
    // Reading bitwidth is the point of this generator, so a p4info that omits
    // one must fail loudly rather than default to something.
    let json = r#"{
      "tables": [{
        "preamble": {"name": "T.t", "id": 1},
        "matchFields": [{"id": 1, "name": "f", "matchType": "EXACT"}],
        "actionRefs": [{"id": 2}]
      }],
      "actions": [{"preamble": {"name": "A.a", "id": 2}, "params": []}]
    }"#;
    let err = p4rt_typegen::generate(json).expect_err("missing bitwidth must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("bitwidth"),
        "the error should name bitwidth, got: {msg}"
    );
}

#[test]
fn an_unsupported_match_kind_is_named() {
    let json = r#"{
      "tables": [{
        "preamble": {"name": "T.t", "id": 1},
        "matchFields": [{"id": 1, "name": "f", "bitwidth": 8, "matchType": "LPM_TERNARY_FUTURE"}],
        "actionRefs": [{"id": 2}]
      }],
      "actions": [{"preamble": {"name": "A.a", "id": 2}, "params": []}]
    }"#;
    let err = p4rt_typegen::generate(json).expect_err("an unknown match kind must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("LPM_TERNARY_FUTURE"),
        "should name the kind, got: {msg}"
    );
    assert!(msg.contains("T.t"), "should name the table, got: {msg}");
}

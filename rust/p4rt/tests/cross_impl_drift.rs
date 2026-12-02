//! Drift between the two implementations.
//!
//! `drift.rs` checks each generator against its own committed output. That
//! cannot catch the failure this file is about: both generators staying
//! self-consistent while *disagreeing with each other* about the same p4info.
//! A new match kind handled on one side only, an `actionRefs` scope one side
//! filters, a field one side drops — each leaves both halves internally
//! consistent and the two languages describing different dataplanes.
//!
//! The p4info is the arbiter, not either generator. For every name it declares
//! — table, match field, action, action parameter — both committed artifacts
//! must mention that name verbatim. The Scala artifact carries them as quoted
//! literals; the Rust artifact carries them as quoted literals and in the doc
//! comments that record each field's origin. Neither may invent a name the
//! p4info does not have.
//!
//! This is deliberately a comparison of *names*, not of generated code. The two
//! encodings are different by design (see rust/README.md), so comparing their
//! text would only ever report that Rust is not Scala. What must not differ is
//! which facts each one took from the p4info.

use std::collections::BTreeSet;

use serde_json::Value;

/// A fixture both implementations generate from.
struct Pair {
    fixture: &'static str,
    p4info: &'static str,
    scala: &'static str,
    rust: &'static str,
}

const PAIRS: &[Pair] = &[
    Pair {
        fixture: "quackmpp_exchange.p4info.json",
        p4info: include_str!("../../../P4R-Type/src/test/resources/quackmpp_exchange.p4info.json"),
        scala: include_str!("../../../P4R-Type/src/test/scala/quackmpp_exchange.scala"),
        rust: include_str!("../../p4rt-fixtures/src/generated/quackmpp.rs"),
    },
    Pair {
        fixture: "matchkinds.p4info.json",
        p4info: include_str!("../../../P4R-Type/src/test/resources/matchkinds.p4info.json"),
        scala: include_str!("../../../P4R-Type/src/test/scala/matchkinds.scala"),
        rust: include_str!("../../p4rt-fixtures/src/generated/matchkinds.rs"),
    },
];

/// Every P4 name a p4info declares: tables, match fields, actions, parameters.
///
/// Only actions a table actually references are included. An action present in
/// the p4info's top-level list but referenced by no table is not something
/// either generator is obliged to emit, so requiring it would be a test about
/// nothing.
fn names_from_p4info(p4info: &str) -> BTreeSet<String> {
    let v: Value = serde_json::from_str(p4info).expect("fixture is valid JSON");
    let mut names = BTreeSet::new();

    let mut actions_by_id = std::collections::HashMap::new();
    for a in v
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = a
            .pointer("/preamble/id")
            .and_then(Value::as_u64)
            .expect("action has an id");
        actions_by_id.insert(id, a);
    }

    for t in v
        .get("tables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let table = t
            .pointer("/preamble/name")
            .and_then(Value::as_str)
            .expect("table has a name");
        names.insert(table.to_string());

        for mf in t
            .get("matchFields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let f = mf
                .get("name")
                .and_then(Value::as_str)
                .expect("match field has a name");
            names.insert(f.to_string());
        }

        for ar in t
            .get("actionRefs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = ar
                .get("id")
                .and_then(Value::as_u64)
                .expect("actionRef has an id");
            let a = actions_by_id
                .get(&id)
                .expect("actionRef resolves to an action");
            let action = a
                .pointer("/preamble/name")
                .and_then(Value::as_str)
                .expect("action has a name");
            names.insert(action.to_string());
            for p in a
                .get("params")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let pn = p
                    .get("name")
                    .and_then(Value::as_str)
                    .expect("param has a name");
                names.insert(pn.to_string());
            }
        }
    }
    names
}

/// Tokens a generated artifact mentions: every double-quoted string, plus every
/// backtick-delimited token, which is where the Rust side records the original
/// P4 names in doc comments.
fn mentions(source: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (open, close) in [('"', '"'), ('`', '`')] {
        let mut rest = source;
        while let Some(start) = rest.find(open) {
            let after = &rest[start + open.len_utf8()..];
            match after.find(close) {
                Some(end) => {
                    out.insert(after[..end].to_string());
                    rest = &after[end + close.len_utf8()..];
                }
                None => break,
            }
        }
    }
    out
}

#[test]
fn both_implementations_take_the_same_names_from_each_p4info() {
    for pair in PAIRS {
        let expected = names_from_p4info(pair.p4info);
        assert!(!expected.is_empty(), "{} declares no names", pair.fixture);

        let scala = mentions(pair.scala);
        let rust = mentions(pair.rust);

        let scala_missing: Vec<_> = expected.difference(&scala).collect();
        let rust_missing: Vec<_> = expected.difference(&rust).collect();

        assert!(
            scala_missing.is_empty(),
            "the Scala artifact for {} never mentions {:?} — either typegen.scala \
             dropped them or the committed output is stale",
            pair.fixture,
            scala_missing,
        );
        assert!(
            rust_missing.is_empty(),
            "the Rust artifact for {} never mentions {:?} — either p4rt-typegen \
             dropped them or the committed output is stale",
            pair.fixture,
            rust_missing,
        );

        // The assertion that is actually about drift between the two: having
        // established both cover the p4info, they necessarily agree on it. State
        // it anyway, so a future change to either side above fails here with the
        // difference named rather than leaving the reader to infer it.
        let scala_facts: BTreeSet<_> = scala.intersection(&expected).collect();
        let rust_facts: BTreeSet<_> = rust.intersection(&expected).collect();
        assert_eq!(
            scala_facts, rust_facts,
            "the two implementations disagree about {}",
            pair.fixture,
        );
    }
}

#[test]
fn neither_implementation_invents_a_name() {
    for pair in PAIRS {
        let expected = names_from_p4info(pair.p4info);

        // Only the Scala side is checked in this direction. Its quoted literals
        // are exactly the P4 names plus the wildcard, so the set is clean enough
        // to compare. The Rust artifact's tokens include prose, `bit<W>` widths
        // and code spans from doc comments, and filtering those would mean
        // encoding the generator's own formatting choices here — a test that
        // breaks on a reworded comment, not on drift.
        let invented: Vec<_> = mentions(pair.scala)
            .into_iter()
            .filter(|m| m.contains('.') && !expected.contains(m))
            // Imports and types are not quoted in generated Scala, but a future
            // template might quote one; a dotted literal that is not a P4 name
            // is the signal, and the wildcard is not dotted.
            .collect();
        assert!(
            invented.is_empty(),
            "the Scala artifact for {} mentions dotted names absent from the p4info: {:?}",
            pair.fixture,
            invented,
        );
    }
}

#[test]
fn the_scala_only_fixtures_are_a_recorded_gap() {
    // counter_only and legacy_actionprofile have Scala generated output and no
    // Rust counterpart, because counters and action profiles are not ported.
    // Asserting it keeps the gap honest: when either is ported, this test fails
    // and whoever ports it adds the fixture to PAIRS above rather than leaving
    // the cross-check silently narrower than it looks.
    let scala_only = ["counter_only", "legacy_actionprofile"];
    let covered: Vec<&str> = PAIRS.iter().map(|p| p.fixture).collect();
    for name in scala_only {
        assert!(
            !covered.iter().any(|c| c.starts_with(name)),
            "{name} now appears in PAIRS — good, but update this test's gap list"
        );
    }
    assert_eq!(
        covered.len(),
        2,
        "PAIRS changed; revisit the gap list above"
    );
}

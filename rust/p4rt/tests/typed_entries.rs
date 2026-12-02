//! The generated types, exercised.
//!
//! `matchkinds` matters more than it looks: its table has five match fields,
//! and that is exactly the shape that failed on the Scala side with a
//! `scala.MatchError` inside `toProto`, because the emitted type was a
//! left-nested pile of pairs while the emitted destructuring expected a flat
//! tuple (ARCHITECTURE.md §4). Here the key is a named struct and the walking
//! code is the library's, so three-or-more fields is not a special case — but
//! it is tested anyway, because that is the bug that shipped.

use p4rt::{Bits, DecodeError, Exact, Lpm, OptionalMatch, Priority, RangeMatch, Table, Ternary};
use p4rt::{TableEntry, TableQuery};

use p4rt_fixtures::matchkinds::match_kinds_acl::{self as acl, MatchKindsAcl};
use p4rt_fixtures::quackmpp::quack_mpp_exchange::{self as exchange, QuackMppExchange};

#[test]
fn table_identity_comes_from_the_p4info() {
    assert_eq!(QuackMppExchange::NAME, "QuackMPP.exchange");
    assert_eq!(QuackMppExchange::ID, 39494761);
    assert_eq!(MatchKindsAcl::NAME, "MatchKinds.acl");
}

#[test]
fn exact_only_entry_roundtrips() {
    let entry = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<7>()),
        },
        exchange::Action::SetWorker {
            worker_id: Bits::lit::<3>(),
            port: Bits::lit::<1>(),
        },
    );
    let proto = entry.to_proto();
    assert_eq!(proto.table_id, 39494761);
    assert_eq!(proto.r#match.len(), 1);
    // Exact-only table: the spec fixes priority at 0 and there is no way to
    // set anything else.
    assert_eq!(proto.priority, 0);
    assert_eq!(
        TableEntry::<QuackMppExchange>::from_proto(&proto).unwrap(),
        entry
    );
}

#[test]
fn five_field_key_roundtrips() {
    // The ARCHITECTURE.md §4 regression.
    let key = acl::Key {
        hdr_ipv4_src_addr: Some(Ternary {
            value: Bits::lit::<0xC0A8_0001>(),
            mask: Bits::lit::<0xFFFF_FF00>(),
        }),
        hdr_ipv4_total_len: Some(RangeMatch {
            low: Bits::lit::<64>(),
            high: Bits::lit::<1500>(),
        }),
        hdr_ipv4_protocol: Some(OptionalMatch(Bits::lit::<6>())),
        hdr_ipv4_dst_addr: Some(Lpm {
            value: Bits::lit::<0x0A00_0000>(),
            prefix_len: 8,
        }),
        meta_bucket: Exact(Bits::lit::<42>()),
    };
    let entry =
        TableEntry::<MatchKindsAcl>::with_priority(key, acl::Action::NoAction, Priority(10));
    let proto = entry.to_proto();
    assert_eq!(
        proto.r#match.len(),
        5,
        "all five fields must reach the wire"
    );
    assert_eq!(proto.priority, 10);
    assert_eq!(
        TableEntry::<MatchKindsAcl>::from_proto(&proto).unwrap(),
        entry
    );
}

#[test]
fn omitted_non_exact_fields_are_absent_from_the_wire() {
    // The spec says a don't-care ternary is expressed by omitting the field,
    // not by sending a zero mask.
    let entry = TableEntry::<MatchKindsAcl>::with_priority(
        acl::Key {
            hdr_ipv4_src_addr: None,
            hdr_ipv4_total_len: None,
            hdr_ipv4_protocol: None,
            hdr_ipv4_dst_addr: None,
            meta_bucket: Exact(Bits::lit::<1>()),
        },
        acl::Action::NoAction,
        Priority(1),
    );
    let proto = entry.to_proto();
    assert_eq!(proto.r#match.len(), 1, "only the mandatory exact field");
    assert_eq!(
        TableEntry::<MatchKindsAcl>::from_proto(&proto).unwrap(),
        entry
    );
}

#[test]
fn non_canonical_wire_encoding_reads_back_equal() {
    // Read-write symmetry at the API level, as the Scala side guarantees for
    // match fields: a switch may answer with a longer encoding.
    let mut proto = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<99>()),
        },
        exchange::Action::NoAction,
    )
    .to_proto();
    if let Some(p4rt::proto::p4::v1::field_match::FieldMatchType::Exact(e)) =
        proto.r#match[0].field_match_type.as_mut()
    {
        e.value = vec![0, 0, 99];
    }
    let decoded = TableEntry::<QuackMppExchange>::from_proto(&proto).unwrap();
    assert_eq!(
        decoded.key.meta_quack_bucket,
        Exact(Bits::<16>::lit::<99>())
    );
}

#[test]
fn action_params_are_canonical_on_the_wire() {
    let entry = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<1>()),
        },
        exchange::Action::SetWorker {
            worker_id: Bits::lit::<7>(),
            port: Bits::lit::<0>(),
        },
    );
    let proto = entry.to_proto();
    let action = proto.action.unwrap().r#type.unwrap();
    let p4rt::proto::p4::v1::table_action::Type::Action(a) = action else {
        panic!("expected a direct action");
    };
    assert_eq!(a.action_id, 28830730);
    assert_eq!(a.params[0].value, vec![7]);
    // Zero is one byte, never the empty string the spec always rejects.
    assert_eq!(a.params[1].value, vec![0]);
}

#[test]
fn wrong_table_id_is_rejected() {
    let mut proto = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<1>()),
        },
        exchange::Action::NoAction,
    )
    .to_proto();
    proto.table_id = 1;
    assert_eq!(
        TableEntry::<QuackMppExchange>::from_proto(&proto),
        Err(DecodeError::WrongTable {
            expected: 39494761,
            found: 1
        })
    );
}

#[test]
fn action_the_table_does_not_permit_is_rejected() {
    let mut proto = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<1>()),
        },
        exchange::Action::NoAction,
    )
    .to_proto();
    if let Some(p4rt::proto::p4::v1::table_action::Type::Action(a)) =
        proto.action.as_mut().and_then(|t| t.r#type.as_mut())
    {
        a.action_id = 999;
    }
    assert_eq!(
        TableEntry::<QuackMppExchange>::from_proto(&proto),
        Err(DecodeError::UnknownAction {
            table: "QuackMPP.exchange",
            action_id: 999
        })
    );
}

#[test]
fn missing_mandatory_exact_field_is_rejected() {
    let mut proto = TableEntry::<QuackMppExchange>::new(
        exchange::Key {
            meta_quack_bucket: Exact(Bits::lit::<1>()),
        },
        exchange::Action::NoAction,
    )
    .to_proto();
    proto.r#match.clear();
    assert_eq!(
        TableEntry::<QuackMppExchange>::from_proto(&proto),
        Err(DecodeError::MissingField {
            table: "QuackMPP.exchange",
            field_id: 1
        })
    );
}

#[test]
fn wildcard_query_carries_no_match_fields() {
    let q = TableQuery::<QuackMppExchange>::all().to_proto();
    assert_eq!(q.table_id, 39494761);
    assert!(q.r#match.is_empty(), "a read-all query matches every entry");
    assert!(q.action.is_none());

    let by_key = TableQuery::<QuackMppExchange>::by_key(exchange::Key {
        meta_quack_bucket: Exact(Bits::lit::<5>()),
    })
    .to_proto();
    assert_eq!(by_key.r#match.len(), 1);
}

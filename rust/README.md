# P4R-Type, in Rust

A p4info becomes Rust types, so a dataplane change that renames a match field
breaks the controller at compile time rather than at 3am. Same claim as the
Scala side; a different mechanism, because Rust cannot express the Scala one.

```
rust/
  p4rt/            the library: match kinds, bit widths, the Table trait, the gRPC client
  p4rt-typegen/    p4info JSON -> Rust source
  p4rt-fixtures/   generated output for the committed p4info fixtures, checked in
```

## Why this is not a transliteration

The Scala encoding is singleton string types indexing match types, tied to a
call site by dependent method types (`matches: TM[table.type]`, see
`ARCHITECTURE.md` §2). Rust has none of the three. The blocking one is concrete:

```console
$ rustc --edition 2021 - <<< 'struct Table<const NAME: &'"'"'static str>;'
error: `&'static str` is forbidden as the type of a const generic parameter
  = note: the only supported types are integers, `bool`, and `char`
```

So a type cannot be indexed by `"QuackMPP.exchange"`. What replaces it is a
trait with associated types, generated per table — and the table name still
lives in the type, as an associated *const*, which is allowed.

| Scala 3 | Rust |
|---|---|
| `type TableMatchFields[TN] = TN match ...` | `trait Table { type Key; type Action; }`, one impl per table |
| `table: String` plus `table.type` | `QuackMppExchange`, a zero-sized type |
| `TM[table.type]` dependent method type | `T::Key`, an associated type |
| `("meta.quack.bucket", Exact)` | `Key { meta_quack_bucket: Exact<Bits<16>> }` |
| `| "*"` union for a wildcard | `TableQuery` with `Option` fields |
| generated `toProto`/`fromProto` match arms | written once, generically, in `p4rt::table` |

## What the Rust encoding gets that the Scala one does not

**Bit widths.** `typegen` reads `matchType` and never `bitwidth`, and
`ARCHITECTURE.md` names the resulting hole the one that matters: an over-large
*value* survives canonicalisation, and a bucket id overflowing `bit<16>` is a
silent misroute. Here the width is a const parameter. A literal that does not
fit is a compile error; anything computed goes through a checked constructor
that returns `Option`. Values arriving *from* a switch are checked too — nothing
stops a target returning something wider than its own p4info declares.

**Priority.** The spec fixes priority at 0 for an exact-only table, and §7 lists
`priority: Int` as unconstrained. Here `Table::Priority` is `NoPriority` for
such a table — there is no integer to set.

**Diagnostics.** A renamed field in Scala reports *"match type could not be
fully reduced"*, downstream on `ActionParams` rather than at the mistake, which
is why the suite asserts only that compilation fails. Rust names it:

```
error[E0560]: struct `exchange::Key` has no field named `meta_quack_bucket_v2`
help: a field with a similar name exists
```

**§4 cannot recur.** That bug — the emitted type was a left-nested pile of pairs
while the emitted `toProto` destructured a flat tuple, so any table with three
or more match fields died with a `MatchError` — needed generated *logic* that
could disagree with the generated *shape*. Nothing is generated here but data; a
key is a named struct and the code that walks it is the library's. Tested anyway
by `five_field_key_roundtrips`, because that is the bug that shipped.

## Tests

```console
cargo test --workspace --all-features
```

- `p4rt/src/*` unit tests — canonicalisation, widths, each match kind.
- `typed_entries.rs` — roundtrips through protobuf, including the five-field table.
- `compile_fail.rs` — code that must **not** compile, with `compile_pass/valid.rs`
  as the control. Deliberately not `trybuild`: it snapshots full stderr, which
  pins the tests to one rustc's wording, and this project already decided
  against asserting on error text. These assert that compilation fails *and*
  that the message still names the mistake.
- `drift.rs` — the checked-in generated code must still be what the generator
  produces, reading the p4info from the Scala test resources. The analogue of
  `TypegenDrift`.
- `cross_impl_drift.rs` — the two implementations must take the *same names*
  from the same p4info. `drift.rs` cannot catch both generators staying
  self-consistent while disagreeing with each other: a match kind handled on one
  side only, or an `actionRefs` scope one side filters, leaves both halves
  internally consistent and the two languages describing different dataplanes.
  The p4info is the arbiter, and it compares names rather than code, because the
  two encodings differ by design and comparing their text would only report that
  Rust is not Scala. It also asserts that `counter_only` and
  `legacy_actionprofile` remain Scala-only, so porting either fails the test
  rather than quietly narrowing the cross-check.

## Regenerating

```console
cargo run -p p4rt-typegen -- P4R-Type/src/test/resources/quackmpp_exchange.p4info.json \
  rust/p4rt-fixtures/src/generated/quackmpp.rs
```

Generated code is committed so a human reviews what changes when a p4info or the
generator moves. `cargo fmt --check` is scoped to `p4rt` and `p4rt-typegen` for
that reason; the generated crate is guarded by the drift test instead.

## Known gaps

- **Counters are not ported.** The Scala API has `CounterEntry` and
  `readCounterEntry`; this has tables only.
- **Action profiles / selectors are not ported.** `legacy_actionprofile.p4info.json`
  has no Rust counterpart yet.
- **No bmv2 integration test.** The Scala side has `Bmv2PipelineSuite` and
  `Bmv2WireSuite`; nothing here has been run against a live
  `simple_switch_grpc`, so the client is compile-verified and unit-tested but
  not wire-verified. This is the largest gap.
- **`actionRefs` scope is ignored.** A `DEFAULT_ONLY` action appears in the
  table's `Action` enum like any other.
- **Packaging.** `p4rt/build.rs` reads the protos from `../../P4R-Type/src/protobuf`
  on purpose, so a proto bump cannot land for Scala and miss Rust. `cargo
  package` would not include files outside the crate, so publishing to crates.io
  needs them vendored or symlinked in first. protoc itself is not a host
  dependency — `protoc-bin-vendored` supplies the compiler and its well-known
  types, so there is nothing to install and every host generates the same code.

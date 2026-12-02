//! What a generated table type provides, and what the library does with it.
//!
//! This is where the Rust encoding parts company with the Scala one. There, a
//! table is a *string value* whose singleton type indexes match types, and
//! `typegen` emits the `toProto`/`fromProto` logic as generated `match` arms.
//! Here a table is a *type* implementing [`Table`], the per-table shapes are
//! associated types, and the conversion below is written once, generically.
//!
//! That difference is why ARCHITECTURE.md §4's bug cannot recur. There, the
//! emitted *type* was a left-nested pile of pairs while the emitted `toProto`
//! destructured a flat tuple, so any table with three or more match fields died
//! with a `MatchError` at runtime — invisible until a p4info had such a table.
//! Generated code here contains no destructuring logic to disagree with the
//! shape: a key is a named struct, and the code that walks it is this file's.

use crate::matchfield::DecodeError;
use crate::proto::p4::v1::{self as p4v1, FieldMatch, action::Param};

/// A table's match key: the generated struct holding one field per match field.
pub trait TableKey: Sized {
    /// In p4info order.
    fn to_field_matches(&self) -> Vec<FieldMatch>;
    fn from_field_matches(fields: &[FieldMatch]) -> Result<Self, DecodeError>;
}

/// The actions a table permits, as the generated enum over exactly its
/// `actionRefs` — so an action the table does not allow is not constructible.
pub trait TableActions: Sized {
    fn action_id(&self) -> u32;
    fn to_params(&self) -> Vec<Param>;
    fn from_proto(action_id: u32, params: &[Param]) -> Result<Self, DecodeError>;
}

/// Whether a table's entries carry a priority, and if so what it is.
///
/// P4Runtime fixes priority at 0 for a table whose fields are all exact, and
/// QuackMPP spec 003 relies on that. The Scala side leaves `priority: Int`
/// unconstrained and lists it as a gap (ARCHITECTURE.md §7); here an
/// exact-only table's entry has no integer to set in the first place.
pub trait PriorityArg {
    fn value(&self) -> i32;
}

/// The priority of an exact-only table: not a number, and not settable.
///
/// Deliberately the only one of the two that is `Default`, so
/// [`TableEntry::new`] exists exactly for the tables where omitting a priority
/// is correct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NoPriority;

impl PriorityArg for NoPriority {
    fn value(&self) -> i32 {
        0
    }
}

/// The priority of a table with a ternary, range or optional field, where the
/// spec requires the controller to choose one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Priority(pub i32);

impl PriorityArg for Priority {
    fn value(&self) -> i32 {
        self.0
    }
}

/// A table in a p4info, as a type.
///
/// The name still lives in the type, as an associated const. It cannot be a
/// const *parameter* — rustc rejects `&'static str` there, which is the whole
/// reason this encoding is not a transliteration of the Scala one.
pub trait Table {
    const NAME: &'static str;
    const ID: u32;
    type Key: TableKey;
    type Action: TableActions;
    type Priority: PriorityArg;
}

/// One entry in a table.
///
/// `Clone`/`Debug`/`PartialEq` are written out rather than derived: `derive`
/// would bound them on `T`, and `T` is a marker type that never appears in a
/// field, so a derived `PartialEq` would demand `QuackMppExchange: PartialEq`
/// for no reason. The bounds belong on the associated types.
pub struct TableEntry<T: Table> {
    pub key: T::Key,
    pub action: T::Action,
    pub priority: T::Priority,
}

impl<T: Table> Clone for TableEntry<T>
where
    T::Key: Clone,
    T::Action: Clone,
    T::Priority: Clone,
{
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            action: self.action.clone(),
            priority: self.priority.clone(),
        }
    }
}

impl<T: Table> core::fmt::Debug for TableEntry<T>
where
    T::Key: core::fmt::Debug,
    T::Action: core::fmt::Debug,
    T::Priority: core::fmt::Debug,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TableEntry")
            .field("table", &T::NAME)
            .field("key", &self.key)
            .field("action", &self.action)
            .field("priority", &self.priority)
            .finish()
    }
}

impl<T: Table> PartialEq for TableEntry<T>
where
    T::Key: PartialEq,
    T::Action: PartialEq,
    T::Priority: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.action == other.action && self.priority == other.priority
    }
}

impl<T: Table> Eq for TableEntry<T>
where
    T::Key: Eq,
    T::Action: Eq,
    T::Priority: Eq,
{
}

impl<T: Table> TableEntry<T>
where
    T::Priority: Default,
{
    /// For a table whose match fields are all exact, where priority is 0 by
    /// specification and there is nothing to pass.
    pub fn new(key: T::Key, action: T::Action) -> Self {
        Self {
            key,
            action,
            priority: T::Priority::default(),
        }
    }
}

impl<T: Table> TableEntry<T> {
    /// For a table with a non-exact field, where the controller must choose a
    /// priority.
    pub fn with_priority(key: T::Key, action: T::Action, priority: T::Priority) -> Self {
        Self {
            key,
            action,
            priority,
        }
    }

    pub fn to_proto(&self) -> p4v1::TableEntry {
        p4v1::TableEntry {
            table_id: T::ID,
            r#match: self.key.to_field_matches(),
            action: Some(p4v1::TableAction {
                r#type: Some(p4v1::table_action::Type::Action(p4v1::Action {
                    action_id: self.action.action_id(),
                    params: self.action.to_params(),
                })),
            }),
            priority: self.priority.value(),
            ..Default::default()
        }
    }

    pub fn from_proto(te: &p4v1::TableEntry) -> Result<Self, DecodeError>
    where
        T::Priority: FromPriority,
    {
        if te.table_id != T::ID {
            return Err(DecodeError::WrongTable {
                expected: T::ID,
                found: te.table_id,
            });
        }
        let action = match te.action.as_ref().and_then(|a| a.r#type.as_ref()) {
            Some(p4v1::table_action::Type::Action(a)) => {
                T::Action::from_proto(a.action_id, &a.params)?
            }
            _ => return Err(DecodeError::MissingAction { table: T::NAME }),
        };
        Ok(Self {
            key: T::Key::from_field_matches(&te.r#match)?,
            action,
            priority: T::Priority::from_priority(te.priority),
        })
    }
}

/// Rebuilds a priority from the wire. Split from [`PriorityArg`] so that
/// `NoPriority` can discard a value a switch sent rather than carry it.
pub trait FromPriority: PriorityArg {
    fn from_priority(v: i32) -> Self;
}

impl FromPriority for NoPriority {
    fn from_priority(_: i32) -> Self {
        NoPriority
    }
}

impl FromPriority for Priority {
    fn from_priority(v: i32) -> Self {
        Priority(v)
    }
}

/// A read query: which entries of a table to match.
///
/// The Scala side spells a wildcard as the string `"*"` inside a union type.
/// Rust has no union types, so absence is `None` — which also means a query
/// cannot accidentally be used as an entry, and an entry cannot be half-built.
pub struct TableQuery<T: Table> {
    pub key: Option<T::Key>,
    pub action: Option<T::Action>,
}

impl<T: Table> Clone for TableQuery<T>
where
    T::Key: Clone,
    T::Action: Clone,
{
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            action: self.action.clone(),
        }
    }
}

impl<T: Table> core::fmt::Debug for TableQuery<T>
where
    T::Key: core::fmt::Debug,
    T::Action: core::fmt::Debug,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TableQuery")
            .field("table", &T::NAME)
            .field("key", &self.key)
            .field("action", &self.action)
            .finish()
    }
}

impl<T: Table> Default for TableQuery<T> {
    fn default() -> Self {
        Self {
            key: None,
            action: None,
        }
    }
}

impl<T: Table> TableQuery<T> {
    /// Every entry in the table.
    pub fn all() -> Self {
        Self::default()
    }

    /// Entries whose key matches.
    pub fn by_key(key: T::Key) -> Self {
        Self {
            key: Some(key),
            action: None,
        }
    }

    pub fn to_proto(&self) -> p4v1::TableEntry {
        p4v1::TableEntry {
            table_id: T::ID,
            r#match: self
                .key
                .as_ref()
                .map(TableKey::to_field_matches)
                .unwrap_or_default(),
            action: self.action.as_ref().map(|a| p4v1::TableAction {
                r#type: Some(p4v1::table_action::Type::Action(p4v1::Action {
                    action_id: a.action_id(),
                    params: a.to_params(),
                })),
            }),
            ..Default::default()
        }
    }
}

/// Helper for a generated key: find a field by id, or report it missing.
pub fn required_field<'a>(
    fields: &'a [FieldMatch],
    field_id: u32,
    table: &'static str,
) -> Result<&'a FieldMatch, DecodeError> {
    fields
        .iter()
        .find(|f| f.field_id == field_id)
        .ok_or(DecodeError::MissingField { table, field_id })
}

/// Helper for a generated key: find an optional field by id.
pub fn optional_field(fields: &[FieldMatch], field_id: u32) -> Option<&FieldMatch> {
    fields.iter().find(|f| f.field_id == field_id)
}

/// Helper for a generated action: find a param by id, or report it missing.
pub fn required_param<'a>(
    params: &'a [Param],
    param_id: u32,
    action: &'static str,
) -> Result<&'a Param, DecodeError> {
    params
        .iter()
        .find(|p| p.param_id == param_id)
        .ok_or(DecodeError::MissingParam { action, param_id })
}

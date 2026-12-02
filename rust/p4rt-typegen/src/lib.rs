//! p4info JSON to Rust types.
//!
//! The Scala `typegen` emits both *types* and *logic*: match types for the
//! shapes, plus `toProto`/`fromProto` bodies full of generated `match` arms.
//! This emits only types and trait impls that fill in ids — the conversion
//! itself is written once, generically, in `p4rt::table`. That is what removes
//! the whole class of bug ARCHITECTURE.md §4 records, where the emitted type
//! and the emitted destructuring logic disagreed about tuple shape.

use heck::{ToSnakeCase, ToUpperCamelCase};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;

/// A match field, as the p4info describes it.
struct MatchFieldDef {
    id: u32,
    name: String,
    bitwidth: u32,
    match_type: String,
}

/// An action parameter.
struct ParamDef {
    id: u32,
    name: String,
    bitwidth: u32,
}

/// An action, with the parameters it takes.
struct ActionDef {
    id: u32,
    name: String,
    params: Vec<ParamDef>,
}

/// A table, with its fields and the actions it permits.
struct TableDef {
    id: u32,
    name: String,
    match_fields: Vec<MatchFieldDef>,
    actions: Vec<ActionDef>,
}

/// Why a p4info could not be turned into types.
#[derive(Debug)]
pub enum GenError {
    Json(String),
    /// A field the generator needs is missing or the wrong shape. Named rather
    /// than swallowed: a p4info that does not carry an id or a bitwidth cannot
    /// produce types that mean anything.
    Shape(String),
    /// A match kind this generator does not emit.
    UnknownMatchKind {
        table: String,
        field: String,
        kind: String,
    },
}

impl std::fmt::Display for GenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Json(e) => write!(f, "p4info is not valid JSON: {e}"),
            Self::Shape(e) => write!(f, "p4info is missing something required: {e}"),
            Self::UnknownMatchKind { table, field, kind } => write!(
                f,
                "table {table} field {field} has match kind {kind}, which this generator does not emit"
            ),
        }
    }
}

impl std::error::Error for GenError {}

/// Rust keywords that a P4 identifier may collide with.
///
/// A P4 field called `type` or `match` is legal and does happen; emitting it
/// bare produces a parse error in generated code, which is a confusing way to
/// learn about it.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "gen",
];

/// A P4 name to a Rust snake_case identifier, escaped if it is a keyword.
fn snake_ident(p4_name: &str) -> String {
    let base = p4_name
        .replace(|c: char| !c.is_ascii_alphanumeric(), "_")
        .to_snake_case();
    if KEYWORDS.contains(&base.as_str()) {
        format!("r#{base}")
    } else {
        base
    }
}

/// A P4 name to a Rust UpperCamelCase identifier.
fn camel_ident(p4_name: &str) -> String {
    p4_name
        .replace(|c: char| !c.is_ascii_alphanumeric(), "_")
        .to_upper_camel_case()
}

/// The leaf of a dotted P4 name: `QuackMPP.set_worker` to `set_worker`.
fn leaf(p4_name: &str) -> &str {
    p4_name.rsplit('.').next().unwrap_or(p4_name)
}

fn get<'a>(v: &'a Value, key: &str, ctx: &str) -> Result<&'a Value, GenError> {
    v.get(key)
        .ok_or_else(|| GenError::Shape(format!("{ctx} has no {key}")))
}

fn get_u32(v: &Value, key: &str, ctx: &str) -> Result<u32, GenError> {
    get(v, key, ctx)?
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| GenError::Shape(format!("{ctx} {key} is not a u32")))
}

fn get_str<'a>(v: &'a Value, key: &str, ctx: &str) -> Result<&'a str, GenError> {
    get(v, key, ctx)?
        .as_str()
        .ok_or_else(|| GenError::Shape(format!("{ctx} {key} is not a string")))
}

/// Parses the parts of a p4info this generator reads.
fn parse(p4info: &Value) -> Result<Vec<TableDef>, GenError> {
    // Actions are listed once at the top level and referenced by id from each
    // table, so index them first.
    let mut actions: HashMap<u32, ActionDef> = HashMap::new();
    for a in p4info
        .get("actions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let pre = get(a, "preamble", "action")?;
        let name = get_str(pre, "name", "action preamble")?.to_string();
        let id = get_u32(pre, "id", &format!("action {name}"))?;
        let mut params = Vec::new();
        for p in a
            .get("params")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let ctx = format!("action {name} param");
            params.push(ParamDef {
                id: get_u32(p, "id", &ctx)?,
                name: get_str(p, "name", &ctx)?.to_string(),
                bitwidth: get_u32(p, "bitwidth", &ctx)?,
            });
        }
        params.sort_by_key(|p| p.id);
        actions.insert(id, ActionDef { id, name, params });
    }

    let mut tables = Vec::new();
    for t in p4info
        .get("tables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let pre = get(t, "preamble", "table")?;
        let name = get_str(pre, "name", "table preamble")?.to_string();
        let id = get_u32(pre, "id", &format!("table {name}"))?;

        let mut match_fields = Vec::new();
        for mf in t
            .get("matchFields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let ctx = format!("table {name} match field");
            let fname = get_str(mf, "name", &ctx)?.to_string();
            let kind = get_str(mf, "matchType", &ctx)?.to_string();
            match kind.as_str() {
                "EXACT" | "LPM" | "TERNARY" | "RANGE" | "OPTIONAL" => {}
                other => {
                    return Err(GenError::UnknownMatchKind {
                        table: name.clone(),
                        field: fname,
                        kind: other.to_string(),
                    });
                }
            }
            match_fields.push(MatchFieldDef {
                id: get_u32(mf, "id", &ctx)?,
                // bitwidth is read here and dropped on the Scala side; it is
                // what makes an over-wide value a type error rather than a
                // silent misroute.
                bitwidth: get_u32(mf, "bitwidth", &ctx)?,
                name: fname,
                match_type: kind,
            });
        }
        match_fields.sort_by_key(|f| f.id);

        let mut table_actions = Vec::new();
        for ar in t
            .get("actionRefs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let aid = get_u32(ar, "id", &format!("table {name} actionRef"))?;
            let a = actions.get(&aid).ok_or_else(|| {
                GenError::Shape(format!("table {name} references unknown action id {aid}"))
            })?;
            table_actions.push(ActionDef {
                id: a.id,
                name: a.name.clone(),
                params: a
                    .params
                    .iter()
                    .map(|p| ParamDef {
                        id: p.id,
                        name: p.name.clone(),
                        bitwidth: p.bitwidth,
                    })
                    .collect(),
            });
        }
        table_actions.sort_by_key(|a| a.id);

        tables.push(TableDef {
            id,
            name,
            match_fields,
            actions: table_actions,
        });
    }
    tables.sort_by_key(|t| t.id);
    Ok(tables)
}

/// Variant names for a table's actions.
///
/// Prefers the leaf name, because `Action::SetWorker` reads better than
/// `Action::QuackMppSetWorker` at every call site. Falls back to the fully
/// qualified name for *all* members of a colliding set, so two actions from
/// different control blocks that share a leaf name stay distinguishable and the
/// choice does not depend on p4info order.
fn variant_names(actions: &[ActionDef]) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for a in actions {
        *counts.entry(camel_ident(leaf(&a.name))).or_default() += 1;
    }
    actions
        .iter()
        .map(|a| {
            let short = camel_ident(leaf(&a.name));
            if counts[&short] > 1 {
                camel_ident(&a.name)
            } else {
                short
            }
        })
        .collect()
}

/// The Rust type of a match field, given its kind and width.
fn field_type(f: &MatchFieldDef) -> String {
    let w = f.bitwidth;
    match f.match_type.as_str() {
        // Exact fields are mandatory: the spec requires every exact field of a
        // table to be present in an entry, so there is no Option here.
        "EXACT" => format!("Exact<Bits<{w}>>"),
        "LPM" => format!("Option<Lpm<Bits<{w}>>>"),
        "TERNARY" => format!("Option<Ternary<Bits<{w}>>>"),
        "RANGE" => format!("Option<RangeMatch<Bits<{w}>>>"),
        "OPTIONAL" => format!("Option<OptionalMatch<Bits<{w}>>>"),
        // parse() rejects anything else before this is reached.
        other => unreachable!("unvalidated match kind {other}"),
    }
}

fn is_exact(f: &MatchFieldDef) -> bool {
    f.match_type == "EXACT"
}

/// Generates a Rust module for every table in a p4info.
pub fn generate(p4info_json: &str) -> Result<String, GenError> {
    let v: Value = serde_json::from_str(p4info_json).map_err(|e| GenError::Json(e.to_string()))?;
    let tables = parse(&v)?;

    let mut out = String::new();
    out.push_str(
        "// @generated by p4rt-typegen from a p4info. Do not edit.\n\
         //\n\
         // Regenerate with `cargo run -p p4rt-typegen -- <p4info.json> <out.rs>`.\n\
         // The drift test in p4rt/tests/ fails if this file and the p4info disagree.\n\
         //\n\
         // Attributes below are outer, not inner: this file is `include!`d into a\n\
         // module, and a macro expansion may not introduce a file-level `#![..]`.\n\n",
    );

    for t in &tables {
        let module = snake_ident(&t.name);
        let ty = camel_ident(&t.name);
        let variants = variant_names(&t.actions);
        let exact_only = t.match_fields.iter().all(is_exact);
        let priority = if exact_only { "NoPriority" } else { "Priority" };

        // Only the helpers this table actually needs: an all-exact table has
        // no optional field to look up, and generated code that is checked in
        // and reviewed should not arrive with warnings.
        let mut helpers: Vec<&str> = Vec::new();
        if t.match_fields.iter().any(is_exact) {
            helpers.push("required_field");
        }
        if t.match_fields.iter().any(|f| !is_exact(f)) {
            helpers.push("optional_field");
        }
        if t.actions.iter().any(|a| !a.params.is_empty()) {
            helpers.push("required_param");
        }
        helpers.sort_unstable();
        let helper_use = match helpers.len() {
            0 => String::new(),
            1 => format!("    use p4rt::table::{};\n", helpers[0]),
            _ => format!("    use p4rt::table::{{{}}};\n", helpers.join(", ")),
        };

        let _ = write!(
            out,
            "/// Table `{name}` (id {id}).\n\
             ///\n\
             /// {nfields} match field(s), {nactions} permitted action(s){prio}.\n\
             #[allow(dead_code)]\n\
             pub mod {module} {{\n\
             \x20   use p4rt::matchfield::MatchFieldCodec as _;\n\
             \x20   use p4rt::proto::p4::v1::{{FieldMatch, action::Param}};\n\
             {helper_use}\
             \x20   #[allow(unused_imports)]\n\
             \x20   use p4rt::{{\n\
             \x20       Bits, DecodeError, Exact, Lpm, NoPriority, OptionalMatch, Priority,\n\
             \x20       RangeMatch, Table, TableActions, TableKey, Ternary,\n\
             \x20   }};\n\n\
             \x20   /// The table itself, as a type.\n\
             \x20   #[derive(Clone, Copy, Debug)]\n\
             \x20   pub struct {ty};\n\n",
            name = t.name,
            id = t.id,
            nfields = t.match_fields.len(),
            nactions = t.actions.len(),
            prio = if exact_only {
                "; all fields exact, so entries carry no priority"
            } else {
                "; has a non-exact field, so entries carry a priority"
            },
            module = module.trim_start_matches("r#"),
            ty = ty,
            helper_use = helper_use,
        );

        // --- the key ---
        out.push_str("    /// The table's match key, one field per p4info match field.\n");
        out.push_str("    #[derive(Clone, Debug, PartialEq, Eq)]\n    pub struct Key {\n");
        for f in &t.match_fields {
            let _ = write!(
                out,
                "        /// `{}` — {}, `bit<{}>` (field id {}).\n        pub {}: {},\n",
                f.name,
                f.match_type.to_lowercase(),
                f.bitwidth,
                f.id,
                snake_ident(&f.name),
                field_type(f),
            );
        }
        out.push_str("    }\n\n");

        out.push_str("    impl TableKey for Key {\n");
        out.push_str("        fn to_field_matches(&self) -> Vec<FieldMatch> {\n");
        if t.match_fields.iter().all(is_exact) {
            // Every field is mandatory, so there is nothing to branch on and a
            // literal reads better than a Vec::new() followed by pushes.
            out.push_str("            vec![\n");
            for f in &t.match_fields {
                let _ = writeln!(
                    out,
                    "                self.{}.to_field_match({}),",
                    snake_ident(&f.name),
                    f.id,
                );
            }
            out.push_str("            ]\n        }\n\n");
        } else {
            out.push_str("            let mut out = Vec::new();\n");
            for f in &t.match_fields {
                let id = f.id;
                let fname = snake_ident(&f.name);
                if is_exact(f) {
                    let _ = writeln!(
                        out,
                        "            out.push(self.{fname}.to_field_match({id}));"
                    );
                } else {
                    let _ = write!(
                        out,
                        "            if let Some(v) = &self.{fname} {{\n\
                         \x20               out.push(v.to_field_match({id}));\n\
                         \x20           }}\n"
                    );
                }
            }
            out.push_str("            out\n        }\n\n");
        }

        out.push_str(
            "        fn from_field_matches(fields: &[FieldMatch]) -> Result<Self, DecodeError> {\n\
             \x20           Ok(Self {\n",
        );
        for f in &t.match_fields {
            let id = f.id;
            let fname = snake_ident(&f.name);
            let tname = &t.name;
            if is_exact(f) {
                let _ = writeln!(
                    out,
                    "                {fname}: Exact::from_field_match(required_field(fields, {id}, \"{tname}\")?)?,"
                );
            } else {
                let ctor = match f.match_type.as_str() {
                    "LPM" => "Lpm",
                    "TERNARY" => "Ternary",
                    "RANGE" => "RangeMatch",
                    "OPTIONAL" => "OptionalMatch",
                    other => unreachable!("unvalidated match kind {other}"),
                };
                let _ = write!(
                    out,
                    "                {fname}: optional_field(fields, {id})\n\
                     \x20                   .map({ctor}::from_field_match)\n\
                     \x20                   .transpose()?,\n"
                );
            }
        }
        out.push_str("            })\n        }\n    }\n\n");

        // --- the actions ---
        out.push_str(
            "    /// Exactly the actions this table permits, per its p4info\n\
             \x20   /// `actionRefs` — an action the table disallows is not constructible.\n\
             \x20   #[derive(Clone, Debug, PartialEq, Eq)]\n\
             \x20   #[allow(clippy::enum_variant_names)]\n\
             \x20   pub enum Action {\n",
        );
        for (a, var) in t.actions.iter().zip(&variants) {
            let _ = writeln!(out, "        /// `{}` (id {}).", a.name, a.id);
            if a.params.is_empty() {
                let _ = writeln!(out, "        {var},");
            } else {
                let _ = writeln!(out, "        {var} {{");
                for p in &a.params {
                    let _ = write!(
                        out,
                        "            /// `{}` — `bit<{}>` (param id {}).\n            {}: Bits<{}>,\n",
                        p.name,
                        p.bitwidth,
                        p.id,
                        snake_ident(&p.name),
                        p.bitwidth,
                    );
                }
                out.push_str("        },\n");
            }
        }
        out.push_str("    }\n\n");

        out.push_str("    impl TableActions for Action {\n");
        out.push_str("        fn action_id(&self) -> u32 {\n            match self {\n");
        for (a, var) in t.actions.iter().zip(&variants) {
            let pat = if a.params.is_empty() {
                String::new()
            } else {
                " { .. }".to_string()
            };
            let _ = writeln!(out, "                Self::{var}{pat} => {},", a.id);
        }
        out.push_str("            }\n        }\n\n");

        out.push_str("        fn to_params(&self) -> Vec<Param> {\n            match self {\n");
        for (a, var) in t.actions.iter().zip(&variants) {
            if a.params.is_empty() {
                let _ = writeln!(out, "                Self::{var} => Vec::new(),");
            } else {
                let binds: Vec<String> = a.params.iter().map(|p| snake_ident(&p.name)).collect();
                let _ = writeln!(
                    out,
                    "                Self::{var} {{ {} }} => vec![",
                    binds.join(", ")
                );
                for (p, b) in a.params.iter().zip(&binds) {
                    let _ = writeln!(
                        out,
                        "                    Param {{ param_id: {}, value: {b}.as_bytes().to_vec() }},",
                        p.id,
                    );
                }
                out.push_str("                ],\n");
            }
        }
        out.push_str("            }\n        }\n\n");

        let _ = write!(
            out,
            "        fn from_proto(action_id: u32, params: &[Param]) -> Result<Self, DecodeError> {{\n\
             \x20           match action_id {{\n"
        );
        for (a, var) in t.actions.iter().zip(&variants) {
            if a.params.is_empty() {
                let _ = writeln!(out, "                {} => Ok(Self::{var}),", a.id);
            } else {
                let _ = writeln!(out, "                {} => Ok(Self::{var} {{", a.id);
                for p in &a.params {
                    let _ = write!(
                        out,
                        "                    {}: Bits::<{}>::from_bytes(\n\
                         \x20                       &required_param(params, {}, \"{}\")?.value,\n\
                         \x20                   )\n\
                         \x20                   .ok_or(DecodeError::WidthOverflow {{ field_id: {}, width: {} }})?,\n",
                        snake_ident(&p.name),
                        p.bitwidth,
                        p.id,
                        a.name,
                        p.id,
                        p.bitwidth,
                    );
                }
                out.push_str("                }),\n");
            }
        }
        let _ = write!(
            out,
            "                other => Err(DecodeError::UnknownAction {{ table: \"{}\", action_id: other }}),\n\
             \x20           }}\n        }}\n    }}\n\n",
            t.name,
        );

        // --- tying it together ---
        let _ = write!(
            out,
            "    impl Table for {ty} {{\n\
             \x20       const NAME: &'static str = \"{name}\";\n\
             \x20       const ID: u32 = {id};\n\
             \x20       type Key = Key;\n\
             \x20       type Action = Action;\n\
             \x20       type Priority = {priority};\n\
             \x20   }}\n}}\n\n",
            ty = ty,
            name = t.name,
            id = t.id,
            priority = priority,
        );
    }

    Ok(out)
}

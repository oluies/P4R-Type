//! Negative tests: code that must not compile.
//!
//! Deliberately not `trybuild`. trybuild compares full stderr against a
//! checked-in snapshot, which pins the tests to one rustc's exact diagnostic
//! wording — and this project already learned that lesson in Scala, where
//! `QuackMppTypegenSuite` asserts only *that* compilation fails and never
//! matches on error text, because every fact pushed into the types made the
//! messages worse. The assertion here is: compilation fails, and the message
//! mentions what the author got wrong. A rustc release that rewords an error
//! does not break these; one that stops naming the field does, which is the
//! regression worth catching.
//!
//! Each case is compiled by building a throwaway crate that path-depends on
//! this one, rather than by invoking rustc with hand-assembled `--extern`
//! flags: cargo places each unit's rlib in its own build directory, so there is
//! no single `-L dependency=` to point at. Sharing `CARGO_TARGET_DIR` with the
//! main build keeps it to one short compile per case.
//!
//! `compile_pass/valid.rs` is the control, for the reason stated in that file.

use std::path::{Path, PathBuf};
use std::process::Command;

fn workspace_dir() -> PathBuf {
    // p4rt/ -> rust/
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("p4rt has a parent")
        .to_path_buf()
}

fn case(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

/// Builds one case file as its own crate. Returns whether it compiled, and the
/// compiler output.
fn compile(case_file: &Path) -> (bool, String) {
    let ws = workspace_dir();
    let stem = case_file
        .file_stem()
        .expect("case has a file name")
        .to_string_lossy()
        .to_string();
    let dir = std::env::temp_dir().join(format!("p4rt-compile-case-{stem}"));
    let src = dir.join("src");
    // Start clean, so nothing from a previous run or a renamed case survives.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&src).expect("can create the throwaway crate");

    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            // An empty [workspace] table stops cargo searching upwards for one.
            "[workspace]\n\
             [package]\n\
             name = \"p4rt-compile-case-{stem}\"\n\
             version = \"0.0.0\"\n\
             edition = \"2024\"\n\
             publish = false\n\n\
             [dependencies]\n\
             p4rt = {{ path = \"{p4rt}\" }}\n\
             p4rt-fixtures = {{ path = \"{fixtures}\" }}\n",
            // The package name must differ per case. Under a shared
            // CARGO_TARGET_DIR, two throwaway crates agreeing on name and
            // version are one unit as far as cargo is concerned, so a case can
            // be handed another case's result without being compiled. That
            // surfaced here as negative tests insisting the bad code compiled.
            // It fails loudly rather than passing quietly — a reused success
            // trips `assert!(!ok)` and a reused failure trips the control — but
            // it costs an hour if the cause is not written down.
            stem = stem,
            p4rt = ws.join("p4rt").display(),
            fixtures = ws.join("p4rt-fixtures").display(),
        ),
    )
    .expect("can write the throwaway manifest");

    std::fs::copy(case_file, src.join("main.rs")).expect("can copy the case in");

    let output = Command::new(env!("CARGO"))
        .arg("build")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(dir.join("Cargo.toml"))
        // Reuse the main build's artifacts; without this each case rebuilds
        // prost and tonic from scratch.
        .env("CARGO_TARGET_DIR", ws.join("target"))
        .output()
        .expect("cargo runs");

    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    (output.status.success(), text)
}

/// The control: a valid controller must compile, or every test below is vacuous.
#[test]
fn control_valid_controller_compiles() {
    let (ok, out) = compile(&case("compile_pass/valid.rs"));
    assert!(
        ok,
        "the valid snippet must compile, else the negative tests prove nothing:\n{out}"
    );
}

fn must_fail(name: &str, mentions: &[&str]) {
    let (ok, out) = compile(&case(name));
    assert!(!ok, "{name} compiled, but must not:\n{out}");
    for m in mentions {
        assert!(
            out.contains(m),
            "{name} failed as required, but the message never mentions {m:?} — \
             the error no longer points at the mistake:\n{out}"
        );
    }
}

#[test]
fn renaming_a_match_field_breaks_the_controller() {
    // The headline guarantee. The diagnostic is also the improvement over the
    // Scala encoding, where a rename reports "match type could not be fully
    // reduced" downstream on ActionParams instead of naming the field.
    must_fail(
        "compile_fail/renamed_match_field.rs",
        &["meta_quack_bucket_v2"],
    );
}

#[test]
fn a_value_too_wide_for_its_field_is_rejected() {
    // Not expressible in the Scala encoding at all: typegen never reads
    // bitwidth, so this value reaches the switch and misroutes silently.
    must_fail("compile_fail/value_too_wide.rs", &["does not fit"]);
}

#[test]
fn an_exact_only_table_takes_no_priority() {
    must_fail(
        "compile_fail/priority_on_exact_only_table.rs",
        &["Priority"],
    );
}

#[test]
fn an_action_the_table_does_not_permit_is_not_nameable() {
    must_fail(
        "compile_fail/action_not_permitted.rs",
        &["SomeOtherTablesAction"],
    );
}

#[test]
fn the_wrong_match_kind_is_rejected() {
    must_fail("compile_fail/wrong_match_kind.rs", &["Ternary"]);
}

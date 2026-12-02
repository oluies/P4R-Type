//! Compiles the P4Runtime protos the Scala side already vendors.
//!
//! Two paths matter here, and both were wrong once.
//!
//! The proto path reaches out of the crate deliberately:
//! `P4R-Type/src/protobuf` is the single source of truth for both languages, so
//! a proto bump cannot land for Scala and silently miss Rust. The cost is that
//! `cargo package` would not include them — packaging for crates.io needs them
//! copied or symlinked in first, which rust/README.md records rather than
//! solves.
//!
//! The compiler and its include path come from `protoc-bin-vendored`, not from
//! the host. `p4runtime.proto` imports `google/protobuf/any.proto`, a
//! well-known type that ships beside protoc rather than in this repo, and a
//! protoc invoked with explicit `-I` flags does not necessarily find its own
//! bundled copy. Homebrew's protoc resolved it; the `protobuf-compiler` package
//! on CI's Ubuntu did not, and the build failed with `google/protobuf/any.proto:
//! File not found` on every import that transitively needed `Any`. Vendoring
//! removes the host from the question entirely: the same protoc and the same
//! well-known types on a laptop and on a runner, with no setup step to forget.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = std::path::Path::new("../../P4R-Type/src/protobuf");
    let files = [
        protos.join("p4/v1/p4runtime.proto"),
        protos.join("p4/v1/p4data.proto"),
        protos.join("p4/config/v1/p4info.proto"),
        protos.join("p4/config/v1/p4types.proto"),
        protos.join("google/rpc/status.proto"),
    ];
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
    }

    let mut config = tonic_prost_build::Config::new();
    config.protoc_executable(protoc_bin_vendored::protoc_bin_path()?);

    tonic_prost_build::configure()
        .build_server(false)
        .build_client(true)
        .include_file("p4rt_protos.rs")
        .compile_with_config(
            config,
            &files,
            // The repo's protos first, then the well-known types that ship with
            // the vendored protoc.
            &[protos.to_path_buf(), protoc_bin_vendored::include_path()?],
        )?;
    Ok(())
}

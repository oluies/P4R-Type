//! Compiles the P4Runtime protos the Scala side already vendors.
//!
//! The path reaches out of the crate deliberately: `P4R-Type/src/protobuf` is
//! the single source of truth for both languages, so a proto bump cannot land
//! for Scala and silently miss Rust. The cost is that `cargo package` would not
//! include them — packaging for crates.io needs them copied or symlinked in
//! first, which is noted in rust/README.md rather than solved here.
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
    tonic_prost_build::configure()
        .build_server(false)
        .build_client(true)
        .include_file("p4rt_protos.rs")
        .compile_protos(&files, &[protos.to_path_buf()])?;
    Ok(())
}

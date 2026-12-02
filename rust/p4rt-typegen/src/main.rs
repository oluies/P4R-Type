//! `p4rt-typegen <p4info.json> [out.rs]`
//!
//! Writes to stdout when no output path is given, so it composes with a
//! pipeline; the checked-in form is produced by passing a path.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, output) = match args.as_slice() {
        [i] => (i.clone(), None),
        [i, o] => (i.clone(), Some(o.clone())),
        _ => {
            eprintln!("usage: p4rt-typegen <p4info.json> [out.rs]");
            return ExitCode::from(2);
        }
    };

    let json = match std::fs::read_to_string(&input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {input}: {e}");
            return ExitCode::FAILURE;
        }
    };

    let rust = match p4rt_typegen::generate(&json) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{input}: {e}");
            return ExitCode::FAILURE;
        }
    };

    match output {
        None => {
            print!("{rust}");
            ExitCode::SUCCESS
        }
        Some(path) => match std::fs::write(&path, rust) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cannot write {path}: {e}");
                ExitCode::FAILURE
            }
        },
    }
}

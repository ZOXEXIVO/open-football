//! Compile-time gate for the production function structure.
//!
//! This is the build-time half of the rule `cargo test -p core --test
//! function_structure` also runs: a module-level `fn` in production code fails
//! the build unless it is `main`, a wasm/C entry point, `#[cfg(test)]` code, or
//! a grandfathered entry in `build/function-structure-baseline.txt`.
//!
//! The scanner is shared with that test (see `build/function_structure.rs`)
//! so the two callers cannot drift. This file is a build script, so its own
//! `main` is exempt from the rule.

#[path = "../../build/function_structure.rs"]
mod function_structure;

use function_structure::FunctionStructureCheck;
use std::path::Path;

fn main() {
    let mut check = FunctionStructureCheck::workspace();
    check.run();

    // Watching src recursively also watches src/match/target, which the
    // viewer writes during this same build. That invalidates core on the
    // next invocation even when no source changed.
    for input in check.build_inputs() {
        println!(
            "cargo:rerun-if-changed={}",
            Path::new("../..").join(input).display()
        );
    }

    // The scanner and optional baseline live here. Watching a missing
    // baseline directly would make every build dirty.
    println!("cargo:rerun-if-changed=../../build");
}

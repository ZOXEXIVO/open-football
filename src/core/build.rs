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

fn main() {
    // The gate reads the whole workspace and the baseline, so a change
    // anywhere in either must rerun it.
    println!("cargo:rerun-if-changed=../../src");
    println!("cargo:rerun-if-changed=../../build/function_structure.rs");
    println!("cargo:rerun-if-changed=../../build/function-structure-baseline.txt");

    let mut check = function_structure::FunctionStructureCheck::workspace();
    check.run();
}

//! Architecture test for production function structure.
//!
//! The scanner itself lives in `build/function_structure.rs` so the `core`
//! build script and this test compile one implementation. The build gate is
//! the primary enforcement; this test keeps the rule runnable in isolation
//! and owns the ignored baseline regenerator.

#[path = "../../../build/function_structure.rs"]
mod function_structure;

use function_structure::FunctionStructureCheck;

#[test]
fn production_code_has_no_module_level_functions() {
    let mut check = FunctionStructureCheck::workspace();
    check.run();
}

#[test]
#[ignore = "regenerates build/function-structure-baseline.txt"]
fn regenerate_baseline() {
    let mut check = FunctionStructureCheck::workspace();
    check.scan();
    check.write_baseline();
}

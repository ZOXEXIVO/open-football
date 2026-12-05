//! Source-level guards on the two shape rules that keep this tree readable.
//!
//! Both are the kind of rule that is obeyed for months and then quietly
//! broken by one hurried edit, at which point nobody notices until the next
//! person reads the file. Prose in `CLAUDE.md` states them; this asserts
//! them, because a rule with no test is a preference.
//!
//! Scoped to the subsystems that have been brought to the rules: the transfer
//! system — `src/transfers` (the market's own model) and
//! `src/country/result/transfers` (the per-country pass that drives it) —
//! `src/club/core` (the club aggregate and its ticks), and `src/club/board`
//! (the boardroom). Widen the roots as other subsystems are cleaned up.

use std::fs;
use std::path::{Path, PathBuf};

/// Walks the transfer system and answers questions about the shape of its
/// sources.
struct ShapeScan;

impl ShapeScan {
    /// This file names the forbidden shapes in prose; it is never an offender.
    const SELF: &'static str = "shape.rs";

    /// Roots the scan covers, relative to the crate.
    const ROOTS: [&'static str; 6] = [
        "src/transfers",
        "src/country/result/transfers",
        "src/club/core",
        "src/club/board",
        "src/club/staff/coach/dossier",
        "src/club/staff/coach/standing",
    ];

    fn sources() -> Vec<PathBuf> {
        let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut out = Vec::new();
        for root in Self::ROOTS {
            Self::walk(&crate_root.join(root), &mut out);
        }
        assert!(
            !out.is_empty(),
            "no sources found under the scan roots — the scanner's paths are \
             wrong, not the codebase"
        );
        out
    }

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                Self::walk(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    fn label(path: &Path) -> String {
        path.to_string_lossy()
            .replace('\\', "/")
            .rsplit_once("/src/")
            .map(|(_, tail)| tail.to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string())
    }

    /// Every line for which `hit` holds, as `path:line  text`. `hit` receives
    /// the raw line and the one above it, so a check can look at the attribute
    /// sitting over a declaration.
    fn offenders(hit: impl Fn(&str, &str) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        for path in Self::sources() {
            if path.file_name().and_then(|f| f.to_str()) == Some(Self::SELF) {
                continue;
            }
            let Ok(src) = fs::read_to_string(&path) else {
                continue;
            };
            let lines: Vec<&str> = src.lines().collect();
            for (index, line) in lines.iter().enumerate() {
                let above = if index == 0 {
                    ""
                } else {
                    lines[index - 1].trim()
                };
                if line.trim_start().starts_with("//") || !hit(line, above) {
                    continue;
                }
                out.push(format!(
                    "{}:{}  {}",
                    Self::label(&path),
                    index + 1,
                    line.trim()
                ));
            }
        }
        out
    }

    /// A `fn` at column 0 is a free function. Everything else hangs off
    /// something.
    fn is_free_fn(line: &str) -> bool {
        let after_vis = line
            .strip_prefix("pub ")
            .or_else(|| {
                line.strip_prefix("pub(")
                    .and_then(|rest| rest.split_once(") "))
                    .map(|(_, tail)| tail)
            })
            .unwrap_or(line);
        for keyword in ["const ", "async ", "unsafe "] {
            if let Some(rest) = after_vis.strip_prefix(keyword) {
                return rest.starts_with("fn ");
            }
        }
        after_vis.starts_with("fn ")
    }

    /// Strips string literals so a path quoted in a message is not mistaken
    /// for a path at a use site.
    fn without_strings(line: &str) -> String {
        let mut stripped = String::with_capacity(line.len());
        let mut in_string = false;
        let mut escaped = false;
        for ch in line.chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            if ch == '"' {
                in_string = true;
                continue;
            }
            stripped.push(ch);
        }
        stripped
    }

    /// `crate::` followed by two or more segments, i.e. a path to an item
    /// rather than to a module the code is merely naming.
    fn names_an_inline_item(line: &str) -> bool {
        let clean = Self::without_strings(line);
        let Some(at) = clean.find("crate::") else {
            return false;
        };
        clean[at + "crate::".len()..]
            .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
            .next()
            .is_some_and(|tail| tail.matches("::").count() >= 1)
    }

    /// Module path segments the scan treats as names, i.e. everything from a
    /// root down to the file, with `mod.rs` standing for its own directory.
    fn module_segments(path: &Path) -> Vec<String> {
        let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let relative = path.strip_prefix(crate_root).unwrap_or(path);
        let mut segments: Vec<String> = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        // `src` and the leading root folder are layout, not module names.
        if segments.first().map(String::as_str) == Some("src") {
            segments.remove(0);
        }
        if let Some(last) = segments.last() {
            if last == "mod.rs" {
                segments.pop();
            } else {
                let trimmed = last.trim_end_matches(".rs").to_string();
                let index = segments.len() - 1;
                segments[index] = trimmed;
            }
        }
        segments
    }
}

/// Every function hangs off a struct that names what it is.
///
/// A unit struct is a perfectly good namespace and is the house pattern —
/// `ClubView::can_accept_player`, `GroupNeedScan::needs`,
/// `ListedTargetScreen::evaluate`. A loose `fn` at module level says nothing
/// about which layer it belongs to, which is how `helpers.rs` came to hold
/// four unrelated ones.
///
/// `#[test]` functions are the only exception; the harness requires them free.
/// Test *helpers* are not exempt — wrap them in an `Fx` struct.
#[test]
fn every_function_hangs_off_a_struct() {
    let offenders = ShapeScan::offenders(|line, above| {
        ShapeScan::is_free_fn(line)
            && !above.starts_with("#[test]")
            && !above.starts_with("#[bench]")
    });

    assert!(
        offenders.is_empty(),
        "no free functions: every fn hangs off a struct that names what it is. \
         A unit struct is a fine namespace. Only `#[test]` fns may be free.\n{}",
        offenders.join("\n")
    );
}

/// A `crate::a::b::Type` written at a use site is a `use` that was never added.
///
/// Import the name, then use it bare — in signatures, in struct fields and at
/// call sites alike. A path inside a string literal is not a violation and the
/// scanner strips it.
///
/// If the name is only wanted by `#[cfg(test)]` code, put the `use` inside the
/// test module rather than at the top of the file — otherwise the lib build
/// reports an import it cannot see used.
#[test]
fn every_type_is_imported_rather_than_spelled_out() {
    let offenders = ShapeScan::offenders(|line, _| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("use ") || trimmed.starts_with("pub use ") {
            return false;
        }
        ShapeScan::names_an_inline_item(line)
    });

    assert!(
        offenders.is_empty(),
        "no inline type paths: `crate::a::b::Type` at a use site is a missing \
         `use`. Import the name, then use it bare.\n{}",
        offenders.join("\n")
    );
}

/// Visibility is `pub(crate)`, `pub(super)` or private — never a spelled-out
/// module path.
///
/// `pub(in crate::r#match::engine::engine)` repeats the module tree on every
/// item and field, and has to be rewritten whenever the module moves. The two
/// shorthands cover every case the crate uses: private within the module,
/// `pub(super)` for the parent, `pub(crate)` for the rest.
#[test]
fn visibility_is_expressed_with_the_shorthands() {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    ShapeScan::walk(&crate_root.join("src"), &mut sources);
    let mut offenders = Vec::new();
    for path in sources {
        if path.file_name().and_then(|f| f.to_str()) == Some(ShapeScan::SELF) {
            continue;
        }
        let Ok(src) = fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") || !line.contains("pub(in ") {
                continue;
            }
            offenders.push(format!(
                "{}:{}  {}",
                ShapeScan::label(&path),
                index + 1,
                line.trim()
            ));
        }
    }

    assert!(
        offenders.is_empty(),
        "no spelled-out visibility scopes: use `pub(crate)` or `pub(super)`.\n{}",
        offenders.join("\n")
    );
}

/// Module names are single words, and a module with parts is a folder.
///
/// `manager_market.rs` is two modules wearing one name: the underscore is the
/// folder boundary somebody declined to make. Splitting it into
/// `manager/{seat, search, shortlist, scorer, market, approach}` is what lets
/// a reader open the one file they want instead of scrolling past two
/// thousand lines of the five they don't.
///
/// So: no underscore in a module segment. If a name needs two words, it needs
/// a directory.
#[test]
fn every_module_name_is_one_word() {
    let mut offenders = Vec::new();
    for path in ShapeScan::sources() {
        if path.file_name().and_then(|f| f.to_str()) == Some(ShapeScan::SELF) {
            continue;
        }
        for segment in ShapeScan::module_segments(&path) {
            if segment.contains('_') {
                offenders.push(format!(
                    "{}  (segment `{}`)",
                    ShapeScan::label(&path),
                    segment
                ));
                break;
            }
        }
    }
    offenders.sort();
    offenders.dedup();

    assert!(
        offenders.is_empty(),
        "no underscored module names: a name that needs two words needs a \
         directory of submodules instead.\n{}",
        offenders.join("\n")
    );
}

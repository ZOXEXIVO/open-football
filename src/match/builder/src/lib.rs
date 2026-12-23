//! Compiles the replay viewer to WebAssembly and stages it for embedding.
//!
//! Meant to be called from a `build.rs`; every entry point reports failure as a
//! human-readable string rather than panicking, because a machine without the
//! wasm target should still be able to build the rest of the project.

#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use flate2::Compression;
use flate2::write::GzEncoder;
use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct MatchViewer;

impl MatchViewer {
    pub const TARGET: &'static str = "wasm32-unknown-unknown";
    pub const OUT_NAME: &'static str = "match_viewer";
    /// Set to skip the (slow) wasm build and keep whatever is already staged.
    pub const SKIP_ENV: &'static str = "OPEN_FOOTBALL_SKIP_MATCH_VIEWER";

    pub fn script_file() -> String {
        format!("{}.js.gz", Self::OUT_NAME)
    }

    pub fn wasm_file() -> String {
        format!("{}_bg.wasm.gz", Self::OUT_NAME)
    }

    /// Tells cargo which viewer sources should trigger a rebuild.
    pub fn watch(crate_dir: &Path) {
        // Cargo watches directories recursively. This includes the GLSL,
        // lookup table and parser embedded alongside the Rust modules.
        for path in [
            "src",
            "fonts",
            "Cargo.toml",
            "Cargo.lock",
            ".cargo/config.toml",
        ] {
            println!("cargo:rerun-if-changed={}", crate_dir.join(path).display());
        }
        if let Some(workspace) = crate_dir.parent() {
            for path in ["shared/src", "shared/Cargo.toml"] {
                println!("cargo:rerun-if-changed={}", workspace.join(path).display());
            }
        }
        println!("cargo:rerun-if-env-changed={}", Self::SKIP_ENV);
    }

    pub fn skipped() -> bool {
        env::var_os(Self::SKIP_ENV).is_some()
    }

    /// Builds the viewer and writes `match_viewer.js.gz` and
    /// `match_viewer_bg.wasm.gz` into `assets_dir`.
    ///
    /// A web-only edit can run the build script again. Reuse staged bytes
    /// when the compiled module, staging recipe and output hashes match.
    pub fn stage(crate_dir: &Path, assets_dir: &Path) -> Result<(), String> {
        let wasm = Self::compile(crate_dir)?;
        let fingerprint = Self::fingerprint(&wasm)?;
        let staging = Self::staging(crate_dir, assets_dir);

        if Self::cached(&staging, assets_dir, &fingerprint) {
            return Self::census(&staging, assets_dir);
        }

        Self::bindgen(&wasm, &staging)?;
        Self::optimize(&staging)?;
        Self::compress(&staging, assets_dir)?;
        Self::stamp_write(
            &staging,
            &format!("{fingerprint}:{}", Self::version(assets_dir)),
        )?;
        Self::census(&staging, assets_dir)
    }

    /// Prints what the staged viewer costs a browser: its bytes, its bytes on
    /// the wire, and its function count — the figure Safari's memory follows,
    /// see [`Self::optimize`]. On a cache hit too, so every build that
    /// considers the viewer says what it is shipping.
    fn census(staging: &Path, assets_dir: &Path) -> Result<(), String> {
        let wasm = staging.join(format!("{}_bg.wasm", Self::OUT_NAME));
        let bytes = fs::read(&wasm)
            .map_err(|error| format!("could not read {}: {}", wasm.display(), error))?;
        let gzipped = fs::metadata(assets_dir.join(Self::wasm_file()))
            .map(|meta| meta.len())
            .map_err(|error| format!("could not read the staged wasm: {}", error))?;
        let functions = Self::functions(&bytes)
            .ok_or_else(|| format!("{} is not a wasm module", wasm.display()))?;
        println!(
            "cargo:warning=match viewer: {} bytes, {} gzipped, {} functions",
            bytes.len(),
            gzipped,
            functions
        );
        Ok(())
    }

    /// How many function bodies the module defines: the entry count of its
    /// code section (id 10). Imports have no body and are not counted, which
    /// is right — an engine compiles bodies, not imports.
    fn functions(wasm: &[u8]) -> Option<u32> {
        // Past the magic number and the version.
        let mut at = 8;
        while at < wasm.len() {
            let id = wasm[at];
            at += 1;
            let size = Self::leb128(wasm, &mut at)?;
            if id == 10 {
                return Self::leb128(wasm, &mut at);
            }
            at = at.checked_add(usize::try_from(size).ok()?)?;
        }
        Some(0)
    }

    fn leb128(bytes: &[u8], at: &mut usize) -> Option<u32> {
        let mut value = 0u64;
        for shift in (0..35).step_by(7) {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return u32::try_from(value).ok();
            }
        }
        None
    }

    /// Scratch space for the raw wasm-bindgen output, and the fingerprint that
    /// decides whether any of it has to be produced again.
    ///
    /// Deliberately NOT `OUT_DIR`. The stamp is only worth keeping if it
    /// outlives the thing it describes, and `OUT_DIR` moves whenever cargo
    /// re-fingerprints the build script — a different profile, a feature
    /// change, a bumped dependency. Under `OUT_DIR` the cache was missed on
    /// every debug/release switch and left 42 staging directories holding 32
    /// distinct fingerprints: ten full wasm-opt runs to arrive at bytes that
    /// were already on disk. Rooted here it survives all of that, and CI keeps
    /// it because `src/match/target` is already a cache mount.
    ///
    /// Keyed by `assets_dir` so two consumers — the server and the dev match
    /// harness — never share a scratch directory. Their nested cargo builds are
    /// serialised by cargo's lock on `src/match/target`; the pipeline that runs
    /// after it is not, and interleaved wasm-bindgen output would stage a
    /// corrupt viewer under a stamp claiming it was good.
    fn staging(crate_dir: &Path, assets_dir: &Path) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        assets_dir.hash(&mut hasher);
        crate_dir
            .join("target")
            .join("viewer-staging")
            .join(format!("{:x}", hasher.finish()))
    }

    /// Runs binaryen over the bindgen output, in place.
    ///
    /// Inlining also reduces the number of functions browsers need to
    /// compile. Record both sizes and the function count on each build.
    /// Bindgen strips target_features, so enable the SIMD instructions used
    /// by the viewer explicitly in Binaryen.
    fn optimize(staging: &Path) -> Result<(), String> {
        let wasm = staging.join(format!("{}_bg.wasm", Self::OUT_NAME));
        let optimized = wasm.with_extension("opt.wasm");

        wasm_opt::OptimizationOptions::new_optimize_for_size_aggressively()
            .enable_feature(wasm_opt::Feature::Simd)
            .enable_feature(wasm_opt::Feature::BulkMemory)
            .enable_feature(wasm_opt::Feature::TruncSat)
            .enable_feature(wasm_opt::Feature::SignExt)
            .enable_feature(wasm_opt::Feature::MutableGlobals)
            .enable_feature(wasm_opt::Feature::ReferenceTypes)
            .enable_feature(wasm_opt::Feature::Multivalue)
            .debug_info(false)
            .run(&wasm, &optimized)
            .map_err(|error| format!("wasm-opt: {}", error))?;

        fs::rename(&optimized, &wasm)
            .map_err(|error| format!("could not replace {}: {}", wasm.display(), error))
    }

    /// Content hash of the compiled wasm, used as the staging cache key.
    fn fingerprint(wasm: &Path) -> Result<String, String> {
        let bytes = fs::read(wasm)
            .map_err(|error| format!("could not read {}: {}", wasm.display(), error))?;
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        // Invalidate derived output when the binding or compression recipe
        // changes, even for an identical compiler artifact.
        include_bytes!("lib.rs").hash(&mut hasher);
        include_bytes!("../Cargo.toml").hash(&mut hasher);
        Ok(format!("{:x}", hasher.finish()))
    }

    fn cached(staging: &Path, assets_dir: &Path, fingerprint: &str) -> bool {
        Self::staged(assets_dir)
            && staging
                .join(format!("{}_bg.wasm", Self::OUT_NAME))
                .is_file()
            && Self::stamp(staging) == Some(format!("{fingerprint}:{}", Self::version(assets_dir)))
    }

    fn stamp_path(staging: &Path) -> PathBuf {
        staging.join("input-fingerprint")
    }

    fn stamp(staging: &Path) -> Option<String> {
        fs::read_to_string(Self::stamp_path(staging))
            .ok()
            .map(|stamp| stamp.trim().to_string())
    }

    /// Written last, so a run that dies half way through re-does the work
    /// rather than declaring a partial staging directory good.
    fn stamp_write(staging: &Path, fingerprint: &str) -> Result<(), String> {
        let path = Self::stamp_path(staging);
        fs::write(&path, fingerprint)
            .map_err(|error| format!("could not write {}: {}", path.display(), error))
    }

    /// Creates empty stand-ins so a consumer that reaches for the staged files
    /// unconditionally — `include_bytes!`, say — still compiles on a machine
    /// with no wasm toolchain. [`MatchViewer::staged`] reports these as absent.
    pub fn ensure_placeholders(assets_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(assets_dir)
            .map_err(|error| format!("could not create {}: {}", assets_dir.display(), error))?;
        for name in [Self::script_file(), Self::wasm_file()] {
            let path = assets_dir.join(name);
            if !path.exists() {
                fs::write(&path, [])
                    .map_err(|error| format!("could not create {}: {}", path.display(), error))?;
            }
        }
        Ok(())
    }

    /// True when a real viewer — not a placeholder — is sitting in `assets_dir`.
    pub fn staged(assets_dir: &Path) -> bool {
        [Self::script_file(), Self::wasm_file()]
            .iter()
            .all(|name| fs::metadata(assets_dir.join(name)).is_ok_and(|meta| meta.len() > 0))
    }

    /// How many bytes the staged wasm inflates to.
    ///
    /// Read off the gzip trailer rather than by inflating: the last four bytes
    /// of a gzip stream are the uncompressed length, and thirty megabytes is a
    /// long way inside the four gigabytes that field can hold. Zero when
    /// nothing is staged.
    ///
    /// The match page needs it because the browser hands JavaScript the
    /// INFLATED bytes as they arrive while `Content-Length` describes the
    /// compressed ones — so a download bar drawn from the response's own
    /// numbers reaches a hundred per cent about a fifth of the way through.
    pub fn inflated_bytes(assets_dir: &Path) -> u64 {
        let Ok(bytes) = fs::read(assets_dir.join(Self::wasm_file())) else {
            return 0;
        };
        let Some(trailer) = bytes.len().checked_sub(4).map(|at| &bytes[at..]) else {
            return 0;
        };
        u64::from(u32::from_le_bytes([
            trailer[0], trailer[1], trailer[2], trailer[3],
        ]))
    }

    /// Short content hash of the staged viewer, for cache busting. `"none"`
    /// when nothing is staged.
    pub fn version(assets_dir: &Path) -> String {
        if !Self::staged(assets_dir) {
            return "none".to_string();
        }
        let Ok(bytes) = fs::read(assets_dir.join(Self::wasm_file())) else {
            return "none".to_string();
        };
        if bytes.is_empty() {
            return "none".to_string();
        }
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        if let Ok(script) = fs::read(assets_dir.join(Self::script_file())) {
            script.hash(&mut hasher);
        }
        let hash = format!("{:x}", hasher.finish());
        hash[..8.min(hash.len())].to_string()
    }

    fn compile(crate_dir: &Path) -> Result<PathBuf, String> {
        if !crate_dir.join("Cargo.toml").exists() {
            return Err(format!("{} is missing", crate_dir.display()));
        }
        if !Self::target_installed() {
            return Err(format!(
                "the {target} target is not installed — run `rustup target add {target}`",
                target = Self::TARGET
            ));
        }

        let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let mut command = Command::new(cargo);
        // Deliberately not `--locked`: `src/match` is its own workspace and
        // shares `src/shared`, whose version inherits the root workspace
        // version. A root version bump makes the viewer lock stale until
        // Cargo rewrites the `shared` entry, so let this nested build do it.
        command.current_dir(crate_dir).args([
            "build",
            "--release",
            "--target",
            Self::TARGET,
        ]);

        // The nested build needs its own target settings, features, flags
        // and output directory, independent of the consuming host.
        for (key, _) in env::vars() {
            if key.starts_with("CARGO_CFG_")
                || key.starts_with("CARGO_FEATURE_")
                || key.starts_with("CARGO_PKG_")
                || key.starts_with("DEP_")
            {
                command.env_remove(key);
            }
        }
        for leaked in [
            "CARGO_ENCODED_RUSTFLAGS",
            "RUSTFLAGS",
            "CARGO_BUILD_RUSTFLAGS",
            "CARGO_BUILD_TARGET",
            "CARGO_BUILD_TARGET_DIR",
            "CARGO_TARGET_DIR",
            "CARGO_MAKEFLAGS",
            "CARGO_MANIFEST_DIR",
            "CARGO_MANIFEST_PATH",
            "CARGO_MANIFEST_LINKS",
            "RUSTC_WORKSPACE_WRAPPER",
            "OUT_DIR",
            "TARGET",
            "HOST",
            "PROFILE",
            "DEBUG",
            "OPT_LEVEL",
            "NUM_JOBS",
        ] {
            command.env_remove(leaked);
        }

        let output = command
            .output()
            .map_err(|error| format!("could not run cargo: {}", error))?;

        if !output.status.success() {
            // Cargo hides a build script's own stderr, so the nested compiler
            // errors have to be re-emitted as warnings or they vanish.
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail: Vec<&str> = stderr.lines().rev().take(25).collect();
            for line in tail.into_iter().rev() {
                println!("cargo:warning=  {}", line);
            }
            return Err("the viewer crate failed to compile".to_string());
        }

        let wasm = crate_dir
            .join("target")
            .join(Self::TARGET)
            .join("release")
            .join(format!("{}.wasm", Self::OUT_NAME));
        if !wasm.exists() {
            return Err(format!("{} was not produced", wasm.display()));
        }
        Ok(wasm)
    }

    fn bindgen(wasm: &Path, staging: &Path) -> Result<(), String> {
        fs::create_dir_all(staging)
            .map_err(|error| format!("could not create {}: {}", staging.display(), error))?;

        let mut bindgen = wasm_bindgen_cli_support::Bindgen::new();
        bindgen
            .input_path(wasm)
            .out_name(Self::OUT_NAME)
            .typescript(false)
            .debug(false)
            .keep_debug(false)
            .remove_name_section(true)
            .remove_producers_section(true);
        bindgen
            .web(true)
            .map_err(|error| format!("wasm-bindgen: {}", error))?;
        bindgen
            .generate(staging)
            .map_err(|error| format!("wasm-bindgen: {}", error))
    }

    /// Moves the wasm-bindgen output into `assets_dir`, gzipped.
    ///
    /// Both hosts serve these bytes directly under Content-Encoding gzip.
    fn compress(staging: &Path, assets_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(assets_dir)
            .map_err(|error| format!("could not create {}: {}", assets_dir.display(), error))?;

        let staged = [Self::script_file(), Self::wasm_file()];

        // Anything else in here gets embedded too, and an earlier build's
        // uncompressed copy would double the binary for nothing. Swept rather
        // than solved with `remove_dir_all` so the two files that belong here
        // keep their timestamps — see `write_if_changed`.
        Self::sweep(assets_dir, &staged);

        for name in [
            format!("{}.js", Self::OUT_NAME),
            format!("{}_bg.wasm", Self::OUT_NAME),
        ] {
            let source = staging.join(&name);
            let bytes = fs::read(&source)
                .map_err(|error| format!("could not read {}: {}", source.display(), error))?;
            let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
            encoder
                .write_all(&bytes)
                .and_then(|()| encoder.finish())
                .map_err(|error| format!("could not compress {}: {}", name, error))
                .and_then(|compressed| {
                    Self::write_if_changed(&assets_dir.join(format!("{}.gz", name)), &compressed)
                        .map_err(|error| format!("could not stage {}: {}", name, error))
                })?;
        }
        Ok(())
    }

    /// Deletes everything in `dir` that is not one of `keep`.
    fn sweep(dir: &Path, keep: &[String]) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if keep.iter().any(|kept| name == kept.as_str()) {
                continue;
            }
            let path = entry.path();
            let _ = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
        }
    }

    /// Writes only when the bytes actually differ.
    ///
    /// These files are embedded by `rust-embed`, which puts them in the
    /// consuming crate's dependency list. Rewriting one with identical
    /// contents still moves its mtime, and that alone is enough to recompile
    /// the web crate and re-link the binary behind it — two minutes of LTO to
    /// arrive back at the same bytes.
    fn write_if_changed(path: &Path, bytes: &[u8]) -> io::Result<()> {
        if fs::read(path).is_ok_and(|existing| existing == bytes) {
            return Ok(());
        }
        fs::write(path, bytes)
    }

    fn target_installed() -> bool {
        let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        Command::new(rustc)
            .args(["--print", "target-libdir", "--target", Self::TARGET])
            .output()
            .map(|output| {
                output.status.success()
                    && Path::new(String::from_utf8_lossy(&output.stdout).trim()).exists()
            })
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "binds the webgl example under MATCH_REVIEW_DIR"]
    fn bind_review_example() {
        let output = PathBuf::from(env::var_os("MATCH_REVIEW_DIR").unwrap());
        let wasm = env::var_os("MATCH_REVIEW_WASM")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .join("target/wasm32-unknown-unknown/release/examples/webgl.wasm")
            });
        MatchViewer::bindgen(&wasm, &output.join("example")).unwrap();
    }

    /// Independent of either host's cache. An old consumer build must never
    /// be able to supply both sides of the comparison.
    #[test]
    #[ignore = "stages a release into a new MATCH_REVIEW_DIR/viewer directory"]
    fn stage_review_viewer() {
        assert!(!MatchViewer::skipped());
        let output = PathBuf::from(env::var_os("MATCH_REVIEW_DIR").unwrap());
        let viewer = output.join("viewer");
        fs::create_dir(&viewer).expect("use a fresh review directory");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        MatchViewer::stage(source, &viewer).unwrap();
        assert!(MatchViewer::staged(&viewer));
        fs::write(output.join("version"), MatchViewer::version(&viewer)).unwrap();
    }

    /// One `() -> ()` type, two functions of it, two empty bodies.
    const TWO_FUNCTIONS: [u8; 28] = [
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // magic, version
        0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // type section
        0x03, 0x03, 0x02, 0x00, 0x00, // function section
        0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b, // code section
    ];

    #[test]
    fn only_a_complete_matching_bundle_is_a_cache_hit() {
        use flate2::read::GzDecoder;
        use std::io::Read;
        use std::process::id;

        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target")
            .join(format!("staging-test-{}", id()));
        let staged = root.join("output");
        let assets = root.join("assets");
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        fs::create_dir(&root).unwrap();
        fs::create_dir(&staged).unwrap();
        MatchViewer::ensure_placeholders(&assets).unwrap();
        assert!(!MatchViewer::staged(&assets));
        assert_eq!(MatchViewer::version(&assets), "none");
        let js = b"export class MatchViewer {}";
        fs::write(staged.join("match_viewer.js"), js).unwrap();
        let raw = staged.join("match_viewer_bg.wasm");
        fs::write(&raw, TWO_FUNCTIONS).unwrap();
        let input = MatchViewer::fingerprint(&raw).unwrap();
        MatchViewer::compress(&staged, &assets).unwrap();
        let version = MatchViewer::version(&assets);
        assert_ne!(version, "none");
        MatchViewer::stamp_write(&staged, &format!("{input}:{version}")).unwrap();
        assert!(MatchViewer::cached(&staged, &assets, &input));
        assert_eq!(
            MatchViewer::inflated_bytes(&assets),
            TWO_FUNCTIONS.len() as u64
        );
        for (file, expected) in [
            (MatchViewer::script_file(), js.as_slice()),
            (MatchViewer::wasm_file(), TWO_FUNCTIONS.as_slice()),
        ] {
            let gz = fs::read(assets.join(file)).unwrap();
            let mut decoded = Vec::new();
            GzDecoder::new(gz.as_slice())
                .read_to_end(&mut decoded)
                .unwrap();
            assert_eq!(decoded, expected);
        }
        let script = assets.join(MatchViewer::script_file());
        fs::write(&script, b"stale").unwrap();
        assert_ne!(MatchViewer::version(&assets), version);
        assert!(!MatchViewer::cached(&staged, &assets, &input));
        fs::remove_file(script).unwrap();
        assert_eq!(MatchViewer::version(&assets), "none");
        MatchViewer::compress(&staged, &assets).unwrap();
        assert_eq!(MatchViewer::version(&assets), version);
        fs::write(&raw, &TWO_FUNCTIONS[..8]).unwrap();
        let next = MatchViewer::fingerprint(&raw).unwrap();
        assert!(!MatchViewer::cached(&staged, &assets, &next));
        MatchViewer::compress(&staged, &assets).unwrap();
        assert_ne!(MatchViewer::version(&assets), version);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires the wasm target and a writable MATCH_REVIEW_DIR"]
    fn rebuild_embedded_shader() {
        let root = PathBuf::from(env::var_os("MATCH_REVIEW_DIR").unwrap());
        let source = root.join("staging-fixture");
        let assets = source.join("viewer");
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("src")).unwrap();
        fs::write(
            source.join("Cargo.toml"),
            r#"[workspace]
[package]
name = "match_viewer"
version = "0.0.0"
edition = "2024"
[lib]
crate-type = ["cdylib"]
[dependencies]
wasm-bindgen = "=0.2.130"
"#,
        )
        .unwrap();
        let lib = source.join("src/lib.rs");
        let shader = source.join("src/scene.frag");
        let code = r#"use wasm_bindgen::prelude::*;
#[wasm_bindgen]
pub struct Fixture;
#[wasm_bindgen]
impl Fixture {
    pub fn shader() -> u32 {
        u32::from(include_bytes!("scene.frag")[0]) + 3
    }
}
"#;
        fs::write(&lib, code).unwrap();
        fs::write(&shader, "a").unwrap();
        assert!(
            Command::new("cargo")
                .current_dir(&source)
                .args(["generate-lockfile", "--offline"])
                .status()
                .unwrap()
                .success()
        );
        let stage = || {
            MatchViewer::stage(&source, &assets).unwrap();
            MatchViewer::version(&assets)
        };
        let first = stage();
        assert_ne!(first, "none");
        let stamp = MatchViewer::stamp_path(&MatchViewer::staging(&source, &assets));
        let modified = || fs::metadata(&stamp).unwrap().modified().unwrap();
        let created = modified();
        assert_eq!(first, stage());
        assert_eq!(created, modified());
        fs::write(&shader, "b").unwrap();
        let second = stage();
        assert_ne!(first, second);
        fs::write(&lib, code.replace("+ 3", "+ 8")).unwrap();
        let third = stage();
        assert_ne!(second, third);
        fs::remove_file(assets.join(MatchViewer::script_file())).unwrap();
        assert!(!MatchViewer::staged(&assets));
        assert_eq!(third, stage());
    }

    #[test]
    fn counts_the_bodies_in_the_code_section() {
        assert_eq!(MatchViewer::functions(&TWO_FUNCTIONS), Some(2));
    }

    #[test]
    fn a_module_without_code_has_no_functions() {
        assert_eq!(MatchViewer::functions(&TWO_FUNCTIONS[..19]), Some(0));
    }

    #[test]
    fn leb128_reads_multi_byte_counts() {
        let mut at = 0;
        assert_eq!(MatchViewer::leb128(&[0xac, 0x02], &mut at), Some(300));
        assert_eq!(at, 2);
        assert_eq!(MatchViewer::leb128(&[0x80], &mut 0), None);
    }
}

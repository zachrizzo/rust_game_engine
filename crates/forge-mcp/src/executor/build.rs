//! Cargo build / test / clippy executors for the AI dev-loop tools.
//!
//! These functions shell out to `cargo` and parse its output.  They do NOT
//! take a `&mut World` because they interact with the host filesystem, not
//! the ECS world; the dispatch arms in `execute_command` simply ignore the
//! world parameter for these variants.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::bridge::EngineResponse;

// ─────────────────────────────────────────────────────────────────────────────
// Project-root resolution (FIX-M)
// ─────────────────────────────────────────────────────────────────────────────

/// Resolve the cargo working directory when no explicit `manifest_path` is
/// supplied.
///
/// Order of precedence:
///   1. `FORGE_PROJECT_ROOT` environment variable (set by the CLI's
///      `forge mcp start --project <path>` handler).
///   2. The current process working directory.
///
/// Returns `None` only if both lookups fail (extremely unusual; would happen on
/// a process whose cwd was deleted).
///
/// Splitting this out keeps the resolution order in one place and lets unit
/// tests assert it without invoking cargo.
pub(crate) fn resolve_project_cwd() -> Option<PathBuf> {
    std::env::var("FORGE_PROJECT_ROOT")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
}

// ─────────────────────────────────────────────────────────────────────────────
// Shared data types
// ─────────────────────────────────────────────────────────────────────────────

/// A single compiler diagnostic (warning or error).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Diagnostic {
    pub file: String,
    pub line: u64,
    pub col: u64,
    pub message: String,
    pub code: String,
}

// ─────────────────────────────────────────────────────────────────────────────
// JSON-line parser (pure function — unit-testable without running cargo)
// ─────────────────────────────────────────────────────────────────────────────

/// Parse a cargo `--message-format=json` stdout stream into two buckets:
/// warnings and errors.  Each line is tried as JSON; lines that are not valid
/// JSON or whose `reason` is not `"compiler-message"` are silently skipped.
pub fn parse_diagnostics(stdout: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if val.get("reason").and_then(|r| r.as_str()) != Some("compiler-message") {
            continue;
        }
        let Some(msg) = val.get("message") else {
            continue;
        };

        let level = msg
            .get("level")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let text = msg
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let code = msg
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let (file, line_no, col_no) = if let Some(spans) = msg.get("spans").and_then(|s| s.as_array()) {
            if let Some(span) = spans.first() {
                let f = span.get("file_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let l = span.get("line_start").and_then(|v| v.as_u64()).unwrap_or(0);
                let c = span.get("column_start").and_then(|v| v.as_u64()).unwrap_or(0);
                (f, l, c)
            } else {
                (String::new(), 0, 0)
            }
        } else {
            (String::new(), 0, 0)
        };

        let diag = Diagnostic {
            file,
            line: line_no,
            col: col_no,
            message: text,
            code,
        };

        match level {
            "error" => errors.push(diag),
            "warning" => warnings.push(diag),
            _ => {} // notes, help, etc. are skipped
        }
    }

    (warnings, errors)
}

// ─────────────────────────────────────────────────────────────────────────────
// cargo test summary parser (pure function — unit-testable)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Default)]
pub struct TestSummary {
    pub ok: bool,
    pub passed: u64,
    pub failed: u64,
    pub ignored: u64,
    pub failures: Vec<String>,
}

/// Parse the human-readable `cargo test` output.
///
/// Looks for lines like:
/// ```text
/// test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
/// ```
/// and the `failures:` block for test names.
///
/// NOTE: panic messages are not included because they appear inline in the
/// streaming output and cannot be reliably extracted from the final summary
/// block.
pub fn parse_test_output(stdout: &str) -> TestSummary {
    // Accumulate counts across all crates so that a failure in an early crate
    // is not lost when a later crate passes.
    let mut total_passed: u64 = 0;
    let mut total_failed: u64 = 0;
    let mut total_ignored: u64 = 0;
    // all_ok stays true only if every "test result:" line is "ok" AND we saw at
    // least one such line.  Starts false so that empty output → ok=false.
    let mut saw_result = false;
    let mut all_ok = true;
    let mut failures: Vec<String> = Vec::new();
    let mut in_failures = false;

    for line in stdout.lines() {
        let trimmed = line.trim();

        // Detect the failures block header.
        if trimmed == "failures:" {
            in_failures = true;
            continue;
        }

        // "test result:" exits the failures block AND is parsed for counts.
        if trimmed.starts_with("test result:") {
            in_failures = false;
        }

        // Collect failure names from the indented list inside the block.
        if in_failures {
            if trimmed.is_empty()
                || trimmed.starts_with("error[")
                || trimmed.starts_with("error:")
            {
                in_failures = false;
                continue;
            }
            // Each failure is listed as a bare test name (no `test ` prefix in
            // the summary failures block).
            if !trimmed.is_empty() && !trimmed.contains("FAILED") {
                failures.push(trimmed.to_string());
            }
            continue;
        }

        // Parse "test result: ok. 5 passed; 0 failed; 0 ignored; ..."
        if let Some(rest) = trimmed.strip_prefix("test result:") {
            let line_ok = rest.trim_start().starts_with("ok");
            saw_result = true;
            if !line_ok {
                all_ok = false;
            }
            // Accumulate counts across all crates (+= instead of =).
            total_passed += extract_count(rest, "passed");
            total_failed += extract_count(rest, "failed");
            total_ignored += extract_count(rest, "ignored");
        }
    }

    TestSummary {
        ok: saw_result && all_ok && total_failed == 0,
        passed: total_passed,
        failed: total_failed,
        ignored: total_ignored,
        failures,
    }
}

fn extract_count(text: &str, label: &str) -> u64 {
    // Pattern: "N label" e.g. "27 passed".
    // Walk all consecutive word pairs in each semicolon-delimited segment.
    for part in text.split(';') {
        let words: Vec<&str> = part.split_whitespace().collect();
        for pair in words.windows(2) {
            if pair[1] == label {
                if let Ok(n) = pair[0].parse::<u64>() {
                    return n;
                }
            }
        }
    }
    0
}

// ─────────────────────────────────────────────────────────────────────────────
// Cargo invocation helper
// ─────────────────────────────────────────────────────────────────────────────

const CARGO_TIMEOUT_SECS: u64 = 600;

struct CargoOutput {
    stdout: String,
    stderr: String,
    success: bool,
    timed_out: bool,
    duration_ms: u128,
}

/// Build a configured (but not yet spawned) `cargo` [`Command`].
///
/// Extracted so that tests can inspect `cmd.get_current_dir()` without
/// actually invoking cargo.  `run_cargo` delegates here for the configuration
/// step.
///
/// CWD resolution (FIX-M):
///   * `manifest_path = Some(p)` → cwd = parent of `p` (highest priority)
///   * `manifest_path = None`    → cwd = `FORGE_PROJECT_ROOT` if set, else
///                                  current process cwd.
///
/// Without this fallback, an MCP server launched from the engine repo would
/// rebuild the engine every time an agent asked to build "their" project.
pub(crate) fn build_cargo_command(args: &[&str], manifest_path: Option<&str>) -> Result<Command, String> {
    // Validate manifest path if provided.
    if let Some(path) = manifest_path {
        if !Path::new(path).exists() {
            return Err(format!("manifest_not_found: {path}"));
        }
    }

    let mut cmd = Command::new("cargo");
    cmd.args(args);
    if let Some(path) = manifest_path {
        cmd.arg("--manifest-path").arg(path);
        // Set cwd to the directory containing the manifest so that cargo
        // always operates relative to the correct project, regardless of the
        // MCP server's own working directory.
        if let Some(parent) = Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
            cmd.current_dir(parent);
        }
    } else if let Some(cwd) = resolve_project_cwd() {
        // No explicit manifest — anchor cargo at the agent's project root
        // (FORGE_PROJECT_ROOT) or the process cwd, NOT wherever the MCP
        // server binary happened to be launched from.
        cmd.current_dir(cwd);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    Ok(cmd)
}

fn run_cargo(args: &[&str], manifest_path: Option<&str>) -> Result<CargoOutput, String> {
    let mut cmd = build_cargo_command(args, manifest_path)?;

    let start = Instant::now();

    // Spawn the child process.  Keep it in scope so we can kill it on timeout.
    let mut child = cmd.spawn().map_err(|e| format!("failed to spawn cargo: {e}"))?;

    // Poll for completion so we can actually enforce the deadline and kill the
    // child if it runs too long.  Using try_wait + sleep(200ms) adds at most
    // 200ms of extra wait on fast builds while keeping the implementation
    // dependency-free (no extra channel/thread needed).
    let timeout = Duration::from_secs(CARGO_TIMEOUT_SECS);
    let poll_interval = Duration::from_millis(200);

    loop {
        match child.try_wait() {
            Err(e) => return Err(format!("cargo wait error: {e}")),
            Ok(Some(_status)) => {
                // Process exited — collect all output.
                let output = child
                    .wait_with_output()
                    .map_err(|e| format!("failed to collect cargo output: {e}"))?;
                return Ok(CargoOutput {
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                    success: output.status.success(),
                    timed_out: false,
                    duration_ms: start.elapsed().as_millis(),
                });
            }
            Ok(None) => {
                // Process still running — check deadline.
                if start.elapsed() >= timeout {
                    // Kill the child; ignore kill errors (process may have just
                    // exited between try_wait and kill).
                    let _ = child.kill();
                    let _ = child.wait(); // reap to avoid a zombie process
                    return Ok(CargoOutput {
                        stdout: String::new(),
                        stderr: "cargo timed out after 600 seconds".into(),
                        success: false,
                        timed_out: true,
                        duration_ms: start.elapsed().as_millis(),
                    });
                }
                std::thread::sleep(poll_interval);
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Public executor functions
// ─────────────────────────────────────────────────────────────────────────────

/// Execute `cargo build` and return a structured response.
pub fn execute_build(
    package: Option<String>,
    release: bool,
    manifest_path: Option<String>,
) -> EngineResponse {
    let mut args: Vec<&str> = vec!["build", "--message-format=json"];

    let pkg_owned;
    if let Some(ref pkg) = package {
        pkg_owned = pkg.clone();
        args.push("--package");
        args.push(&pkg_owned);
    }
    if release {
        args.push("--release");
    }

    let mp_ref = manifest_path.as_deref();
    let result = match run_cargo(&args, mp_ref) {
        Ok(r) => r,
        Err(e) if e.starts_with("manifest_not_found") => {
            return EngineResponse::error("manifest_not_found", e);
        }
        Err(e) => return EngineResponse::error("cargo_error", e),
    };

    if result.timed_out {
        return EngineResponse::error_with_suggestion(
            "cargo_timeout",
            "cargo build exceeded 600 second timeout",
            "Reduce scope or use --package",
        );
    }

    let (warnings, errors) = parse_diagnostics(&result.stdout);
    let ok = result.success && errors.is_empty();

    EngineResponse::success(serde_json::json!({
        "ok": ok,
        "warnings": serde_json::to_value(&warnings).unwrap_or(serde_json::json!([])),
        "errors": serde_json::to_value(&errors).unwrap_or(serde_json::json!([])),
        "duration_ms": result.duration_ms,
    }))
}

/// Execute `cargo test` and return a structured response.
pub fn execute_test(
    package: Option<String>,
    test_name: Option<String>,
    manifest_path: Option<String>,
) -> EngineResponse {
    let mut args: Vec<String> = vec!["test".into()];

    if let Some(ref pkg) = package {
        args.push("--package".into());
        args.push(pkg.clone());
    }
    if let Some(ref name) = test_name {
        args.push(name.clone());
    }

    let args_ref: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let mp_ref = manifest_path.as_deref();

    let result = match run_cargo(&args_ref, mp_ref) {
        Ok(r) => r,
        Err(e) if e.starts_with("manifest_not_found") => {
            return EngineResponse::error("manifest_not_found", e);
        }
        Err(e) => return EngineResponse::error("cargo_error", e),
    };

    if result.timed_out {
        return EngineResponse::error_with_suggestion(
            "cargo_timeout",
            "cargo test exceeded 600 second timeout",
            "Reduce scope or use --package",
        );
    }

    // Combine stdout + stderr because cargo test writes some output to stderr.
    let combined = format!("{}\n{}", result.stdout, result.stderr);
    let summary = parse_test_output(&combined);

    EngineResponse::success(serde_json::json!({
        "ok": result.success && summary.failed == 0,
        "passed": summary.passed,
        "failed": summary.failed,
        "ignored": summary.ignored,
        "duration_ms": result.duration_ms,
        "failures": summary.failures,
    }))
}

/// Execute `cargo clippy` and return a structured response.
pub fn execute_clippy(
    package: Option<String>,
    manifest_path: Option<String>,
) -> EngineResponse {
    // IMPORTANT: --message-format must come BEFORE `--` to be a cargo arg,
    // not a rustc arg.
    // IMPORTANT: --message-format=json (not json-render-diagnostics) emits
    // machine-readable compiler-message JSON lines to stdout that parse_diagnostics
    // can consume.  json-render-diagnostics emits human text to stderr only.
    let mut args: Vec<&str> = vec!["clippy", "--message-format=json"];

    let pkg_owned;
    if let Some(ref pkg) = package {
        pkg_owned = pkg.clone();
        args.push("--package");
        args.push(&pkg_owned);
    }

    // -D warnings promotes clippy warnings to errors at the rustc level.
    args.push("--");
    args.push("-D");
    args.push("warnings");

    let mp_ref = manifest_path.as_deref();
    let result = match run_cargo(&args, mp_ref) {
        Ok(r) => r,
        Err(e) if e.starts_with("manifest_not_found") => {
            return EngineResponse::error("manifest_not_found", e);
        }
        Err(e) => return EngineResponse::error("cargo_error", e),
    };

    if result.timed_out {
        return EngineResponse::error_with_suggestion(
            "cargo_timeout",
            "cargo clippy exceeded 600 second timeout",
            "Reduce scope or use --package",
        );
    }

    let (warnings, errors) = parse_diagnostics(&result.stdout);
    // With -D warnings, any warning becomes an error at the exit-code level.
    // We still report both buckets but treat either as ok=false.
    let ok = result.success && errors.is_empty() && warnings.is_empty();

    EngineResponse::success(serde_json::json!({
        "ok": ok,
        "warnings": serde_json::to_value(&warnings).unwrap_or(serde_json::json!([])),
        "errors": serde_json::to_value(&errors).unwrap_or(serde_json::json!([])),
        "duration_ms": result.duration_ms,
    }))
}

// ─────────────────────────────────────────────────────────────────────────────
// Unit tests (no cargo invocation — feed synthetic JSON lines)
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// A realistic `compiler-message` JSON line as emitted by cargo's JSON output.
    fn make_compiler_message(level: &str, message: &str, file: &str, line: u64, col: u64, code: &str) -> String {
        serde_json::json!({
            "reason": "compiler-message",
            "package_id": "my_crate 0.1.0",
            "target": { "name": "my_crate" },
            "message": {
                "level": level,
                "message": message,
                "code": { "code": code, "explanation": null },
                "spans": [
                    {
                        "file_name": file,
                        "line_start": line,
                        "line_end": line,
                        "column_start": col,
                        "column_end": col + 5,
                        "is_primary": true
                    }
                ],
                "children": []
            }
        })
        .to_string()
    }

    #[test]
    fn test_parse_diagnostics_empty() {
        let (warnings, errors) = parse_diagnostics("");
        assert!(warnings.is_empty());
        assert!(errors.is_empty());
    }

    #[test]
    fn test_parse_diagnostics_skips_non_json() {
        let input = "   Compiling my_crate v0.1.0\n    Finished dev [unoptimized] target(s) in 1.23s\n";
        let (warnings, errors) = parse_diagnostics(input);
        assert!(warnings.is_empty());
        assert!(errors.is_empty());
    }

    #[test]
    fn test_parse_diagnostics_single_warning() {
        let line = make_compiler_message("warning", "unused variable `x`", "src/main.rs", 42, 5, "unused_variables");
        let (warnings, errors) = parse_diagnostics(&line);
        assert_eq!(warnings.len(), 1);
        assert!(errors.is_empty());
        assert_eq!(warnings[0].file, "src/main.rs");
        assert_eq!(warnings[0].line, 42);
        assert_eq!(warnings[0].col, 5);
        assert_eq!(warnings[0].message, "unused variable `x`");
        assert_eq!(warnings[0].code, "unused_variables");
    }

    #[test]
    fn test_parse_diagnostics_single_error() {
        let line = make_compiler_message("error", "cannot borrow `x` as mutable", "src/lib.rs", 10, 3, "E0596");
        let (warnings, errors) = parse_diagnostics(&line);
        assert!(warnings.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].file, "src/lib.rs");
        assert_eq!(errors[0].line, 10);
        assert_eq!(errors[0].col, 3);
        assert_eq!(errors[0].code, "E0596");
    }

    #[test]
    fn test_parse_diagnostics_mixed() {
        let w = make_compiler_message("warning", "dead code", "src/foo.rs", 7, 1, "dead_code");
        let e = make_compiler_message("error", "type mismatch", "src/bar.rs", 99, 12, "E0308");
        let other = serde_json::json!({ "reason": "build-finished", "success": true }).to_string();
        let input = format!("{w}\n{e}\n{other}\nnot json at all\n");
        let (warnings, errors) = parse_diagnostics(&input);
        assert_eq!(warnings.len(), 1);
        assert_eq!(errors.len(), 1);
        assert_eq!(warnings[0].file, "src/foo.rs");
        assert_eq!(errors[0].file, "src/bar.rs");
    }

    #[test]
    fn test_parse_diagnostics_no_code_field() {
        // When compiler emits a message without a code (e.g. a note), code should be "".
        let line = serde_json::json!({
            "reason": "compiler-message",
            "message": {
                "level": "warning",
                "message": "some warning",
                "code": null,
                "spans": []
            }
        })
        .to_string();
        let (warnings, _errors) = parse_diagnostics(&line);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, "");
        assert_eq!(warnings[0].file, "");
        assert_eq!(warnings[0].line, 0);
    }

    #[test]
    fn test_parse_test_output_passing() {
        let output = "running 5 tests\ntest a ... ok\ntest b ... ok\n\ntest result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; finished in 0.01s\n";
        let summary = parse_test_output(output);
        assert!(summary.ok);
        assert_eq!(summary.passed, 5);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.ignored, 1);
        assert!(summary.failures.is_empty());
    }

    #[test]
    fn test_parse_test_output_failures() {
        let output = "running 3 tests\ntest a ... ok\ntest b ... FAILED\ntest c ... ok\n\nfailures:\n    b\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored;\n";
        let summary = parse_test_output(output);
        assert!(!summary.ok);
        assert_eq!(summary.passed, 2);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.failures, vec!["b"]);
    }

    #[test]
    fn test_parse_test_output_empty() {
        let summary = parse_test_output("");
        assert!(!summary.ok); // no "test result: ok" found
        assert_eq!(summary.passed, 0);
        assert_eq!(summary.failed, 0);
    }

    #[test]
    fn test_extract_count() {
        assert_eq!(extract_count("27 passed; 0 failed; 3 ignored", "passed"), 27);
        assert_eq!(extract_count("27 passed; 0 failed; 3 ignored", "failed"), 0);
        assert_eq!(extract_count("27 passed; 0 failed; 3 ignored", "ignored"), 3);
        assert_eq!(extract_count("no numbers here", "passed"), 0);
    }

    // ── New tests for FIX-G ──────────────────────────────────────────────────

    /// FIX-G Defect 2: a failure in the first crate must not be hidden by a
    /// passing second crate.
    #[test]
    fn parse_test_output_multi_crate_failure() {
        // Crate 1 fails, crate 2 passes.
        let output = "\
running 5 tests\n\
test a ... ok\n\
test b ... ok\n\
test c ... ok\n\
test d ... ok\n\
test e ... ok\n\
\n\
test result: ok. 5 passed; 0 failed; 0 ignored;\n\
\n\
running 2 tests\n\
test x ... ok\n\
test y ... FAILED\n\
\n\
failures:\n\
    y\n\
\n\
test result: FAILED. 1 passed; 1 failed; 0 ignored;\n";
        let summary = parse_test_output(output);
        assert!(!summary.ok, "ok should be false when any crate fails");
        assert_eq!(summary.passed, 6, "passed must be accumulated across crates");
        assert_eq!(summary.failed, 1);
        assert!(summary.failures.contains(&"y".to_string()));
    }

    /// FIX-G Defect 2: counts accumulate across two passing crates.
    #[test]
    fn parse_test_output_multi_crate_all_pass() {
        let output = "\
test result: ok. 5 passed; 0 failed; 1 ignored;\n\
test result: ok. 3 passed; 0 failed; 0 ignored;\n";
        let summary = parse_test_output(output);
        assert!(summary.ok);
        assert_eq!(summary.passed, 8);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.ignored, 1);
    }

    /// FIX-G Defect 3: build_cargo_command sets current_dir to the manifest's
    /// parent directory.  We do NOT actually invoke cargo here.
    ///
    /// This test uses a real filesystem path that is guaranteed to exist
    /// (the workspace Cargo.toml) so that the existence check inside
    /// build_cargo_command passes.
    #[test]
    fn cwd_resolution() {
        // Find the workspace Cargo.toml at the repo root two levels above this
        // source file, or fall back to /tmp.  We just need *any* real file.
        let manifest = std::env::current_dir()
            .ok()
            .map(|d| d.join("Cargo.toml"))
            .filter(|p| p.exists());

        let manifest_str;
        let (manifest_arg, expected_parent) = match manifest {
            Some(ref p) => {
                manifest_str = p.to_string_lossy().to_string();
                let parent = p.parent().unwrap().to_path_buf();
                (manifest_str.as_str(), Some(parent))
            }
            None => {
                // If we can't find a Cargo.toml just skip rather than fail.
                return;
            }
        };

        // build_cargo_command validates existence, so use a real manifest.
        let cmd = build_cargo_command(&["build"], Some(manifest_arg))
            .expect("build_cargo_command should succeed with a valid manifest");

        let got_cwd = cmd.get_current_dir().map(|p| p.to_path_buf());
        assert_eq!(
            got_cwd,
            expected_parent,
            "current_dir should be the parent of the manifest"
        );
    }

    // ── FIX-M: cwd resolution order ──────────────────────────────────────────
    //
    // These tests mutate the FORGE_PROJECT_ROOT env var, which is process-wide.
    // Rust runs tests in parallel by default, so we serialize them with a
    // shared mutex to avoid interleaved set_var/remove_var calls leaking state
    // between tests.

    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    /// Helper: scope-guard that restores FORGE_PROJECT_ROOT on drop. Lets each
    /// test mutate the env without leaking the change to other tests in this
    /// (or any other) module.
    struct EnvGuard {
        prev: Option<String>,
        _lock: std::sync::MutexGuard<'static, ()>,
    }

    impl EnvGuard {
        fn new() -> Self {
            let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let prev = std::env::var("FORGE_PROJECT_ROOT").ok();
            // Start each test from a clean slate. set_var/remove_var are
            // marked unsafe in the 2024 edition because they aren't
            // thread-safe with concurrent getenv calls; ENV_LOCK serializes
            // every test in this module that touches the var, and the
            // surrounding code in this crate only reads it once per cargo
            // invocation, so we're sound here.
            unsafe {
                std::env::remove_var("FORGE_PROJECT_ROOT");
            }
            Self { prev, _lock: lock }
        }
        fn set(&self, value: &str) {
            // SAFETY: serialized by ENV_LOCK; see EnvGuard::new.
            unsafe {
                std::env::set_var("FORGE_PROJECT_ROOT", value);
            }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: serialized by ENV_LOCK; see EnvGuard::new.
            unsafe {
                match &self.prev {
                    Some(v) => std::env::set_var("FORGE_PROJECT_ROOT", v),
                    None => std::env::remove_var("FORGE_PROJECT_ROOT"),
                }
            }
        }
    }

    /// FIX-M: when FORGE_PROJECT_ROOT is set and manifest_path is None, the
    /// cargo command's cwd is the env-var value.
    #[test]
    fn fixm_cwd_from_env_var_when_no_manifest() {
        let guard = EnvGuard::new();
        // Use /tmp because it exists on every supported platform.
        guard.set("/tmp");
        let cmd = build_cargo_command(&["build"], None)
            .expect("build_cargo_command should succeed without a manifest");
        assert_eq!(
            cmd.get_current_dir().map(|p| p.to_path_buf()),
            Some(PathBuf::from("/tmp")),
            "cwd should come from FORGE_PROJECT_ROOT when manifest_path is None"
        );
    }

    /// FIX-M: when both FORGE_PROJECT_ROOT *and* manifest_path are supplied,
    /// the manifest's parent wins.
    #[test]
    fn fixm_manifest_path_overrides_env_var() {
        let guard = EnvGuard::new();
        guard.set("/tmp");

        // Need a real existing manifest for build_cargo_command's existence
        // check; use the current crate's Cargo.toml — guaranteed present.
        let manifest = std::env::current_dir()
            .ok()
            .map(|d| d.join("Cargo.toml"))
            .filter(|p| p.exists());
        let Some(manifest) = manifest else {
            // No Cargo.toml in cwd — extremely unlikely in `cargo test`, but
            // skip rather than fail to keep the test resilient.
            return;
        };
        let manifest_str = manifest.to_string_lossy().to_string();
        let expected_parent = manifest.parent().unwrap().to_path_buf();

        let cmd = build_cargo_command(&["build"], Some(&manifest_str))
            .expect("build_cargo_command should succeed with a valid manifest");

        assert_eq!(
            cmd.get_current_dir().map(|p| p.to_path_buf()),
            Some(expected_parent),
            "manifest_path's parent should win over FORGE_PROJECT_ROOT"
        );
    }

    /// FIX-M: when FORGE_PROJECT_ROOT is unset and manifest_path is None,
    /// the cwd falls back to the current process cwd.
    #[test]
    fn fixm_falls_back_to_process_cwd_when_env_var_unset() {
        let _guard = EnvGuard::new(); // EnvGuard removes the var on construction
        let cmd = build_cargo_command(&["build"], None)
            .expect("build_cargo_command should succeed without a manifest");
        let process_cwd = std::env::current_dir().ok();
        assert_eq!(
            cmd.get_current_dir().map(|p| p.to_path_buf()),
            process_cwd,
            "cwd should fall back to the process cwd when no env var and no manifest"
        );
    }

    /// FIX-M: an empty FORGE_PROJECT_ROOT is ignored and we fall through to
    /// the process cwd, matching `resolve_project_cwd`'s contract.
    #[test]
    fn fixm_empty_env_var_falls_through_to_cwd() {
        let guard = EnvGuard::new();
        guard.set("");
        let cmd = build_cargo_command(&["build"], None)
            .expect("build_cargo_command should succeed without a manifest");
        let process_cwd = std::env::current_dir().ok();
        assert_eq!(
            cmd.get_current_dir().map(|p| p.to_path_buf()),
            process_cwd,
            "empty FORGE_PROJECT_ROOT should be treated as unset"
        );
    }

    /// FIX-M: `resolve_project_cwd` itself returns the env var verbatim when
    /// set, regardless of whether the path exists. Cargo will surface a
    /// useful error if the dir is missing; we don't want to silently swallow
    /// the user's configured path.
    #[test]
    fn fixm_resolve_project_cwd_returns_env_var_verbatim() {
        let guard = EnvGuard::new();
        guard.set("/definitely/not/a/real/path");
        assert_eq!(
            resolve_project_cwd(),
            Some(PathBuf::from("/definitely/not/a/real/path"))
        );
    }

    /// FIX-G Defect 1: integration-style smoke test — invoke real cargo on a
    /// deliberately broken project and assert that parse_diagnostics actually
    /// returns errors.
    ///
    /// Run with:  cargo test -p forge-mcp -- --ignored execute_build_json_format
    #[test]
    #[ignore = "requires cargo + filesystem access; run manually"]
    fn execute_build_json_format_integration() {
        use std::fs;

        let dir = std::path::PathBuf::from("/tmp/broken-check");
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"broken_check\"\nversion = \"0.0.1\"\nedition = \"2021\"\n[lib]\npath = \"src/lib.rs\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("src/lib.rs"),
            "pub fn broken() -> i32 {\n    let x: i32 = \"not an int\";\n    undefined_function();\n    x\n}\n",
        )
        .unwrap();

        let manifest = dir.join("Cargo.toml").to_string_lossy().to_string();
        let response = execute_build(None, false, Some(manifest));
        let data = match response {
            crate::bridge::EngineResponse::Success(v) => v,
            crate::bridge::EngineResponse::Error { message, .. } => {
                panic!("execute_build returned error: {message}");
            }
        };

        assert_eq!(
            data["ok"].as_bool().unwrap_or(true),
            false,
            "broken crate should not build ok"
        );
        let errors = data["errors"].as_array().expect("errors must be an array");
        assert!(
            errors.len() >= 2,
            "expected at least 2 errors, got {}; --message-format=json is required",
            errors.len()
        );
        // Verify file attribution
        assert!(
            errors.iter().any(|e| e["file"].as_str().unwrap_or("").contains("lib.rs")),
            "at least one error should point to src/lib.rs"
        );
    }
}

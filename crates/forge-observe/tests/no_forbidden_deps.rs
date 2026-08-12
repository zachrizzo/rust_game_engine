/// Guard against re-introducing dependency cycles through forge-observe.
///
/// forge-app depends on forge-observe. A number of higher-level crates depend
/// on forge-app (forge-renderer, forge-physics, forge-scene, forge-window, …).
/// Adding any of those to forge-observe's [dependencies] would produce a cargo
/// cycle and break the workspace build.
///
/// This test reads Cargo.toml at compile time (via include_str!) and asserts
/// that none of the forbidden crate names appear in the [dependencies] block.
/// It runs on every `cargo test -p forge-observe` invocation, including CI.
#[test]
fn no_forbidden_deps_in_cargo_toml() {
    let manifest = include_str!("../Cargo.toml");

    // Extract only the [dependencies] section so comments in earlier sections
    // (e.g. the warning block itself) do not produce false positives.
    let deps_section = manifest
        .split("[dependencies]")
        .nth(1)
        .expect("Cargo.toml must contain a [dependencies] section");

    // Stop at the next section header so we don't scan [dev-dependencies] etc.
    let deps_section = deps_section.split("\n[").next().unwrap_or(deps_section);

    // Crates that depend (directly or transitively) on forge-app and therefore
    // must never appear as deps of forge-observe.  See the comment block at the
    // top of Cargo.toml for full cycle paths.
    let forbidden: &[&str] = &[
        "forge-renderer",
        "forge-physics",
        "forge-scene",
        "forge-window",
        "forge-audio",
        "forge-cli",
        "forge-demo",
        "forge-gameplay",
        "forge-terrain",
        "forge-asset",
    ];

    let mut violations: Vec<&str> = Vec::new();
    for &crate_name in forbidden {
        // Match the crate name followed by whitespace or '=' to avoid false
        // positives where the name is a substring of an allowed crate name.
        let pattern_eq = format!("{} =", crate_name);
        let pattern_ws = format!("{}\t", crate_name);
        if deps_section.contains(&*pattern_eq) || deps_section.contains(&*pattern_ws) {
            violations.push(crate_name);
        }
    }

    assert!(
        violations.is_empty(),
        "forge-observe Cargo.toml has forbidden [dependencies] that would create a \
         cycle with forge-app: {:?}\n\
         These crates depend (directly or transitively) on forge-app. \
         See the comment block at the top of [dependencies] in Cargo.toml for \
         the full explanation and the inversion pattern to use instead.",
        violations
    );
}

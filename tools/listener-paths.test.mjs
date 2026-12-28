// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The listener workflow's path filter names what purlis-core builds (#10537). Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { test } from "node:test";

import { builtWith, embedsIn, generatedFrom, missing, modulesIn } from "./listener-paths.mjs";

// In the shape `cargo metadata --no-deps` prints: a dependency on a crate of the workspace has a
// `path`, one from the registry has none, and a normal dependency's `kind` is null.
const dep = (name, kind = null) => ({ name, kind, path: `/w/crates/${name}` });
const pkg = (name, dependencies = []) => ({
  name,
  manifest_path: `/w/crates/${name}/Cargo.toml`,
  dependencies,
});
const WORKSPACE = {
  workspace_root: "/w",
  packages: [
    pkg("purlis-core", [
      dep("skills"),
      dep("fake-forge", "dev"),
      dep("purlis-core", "dev"),
      { name: "serde", kind: null },
    ]),
    pkg("skills", [dep("unicode"), dep("stand-in", "dev")]),
    pkg("unicode", [dep("generator", "build")]),
    pkg("generator"),
    pkg("fake-forge", [dep("purlis-core")]),
    pkg("stand-in"),
    pkg("purlis-cli", [dep("purlis-core")]),
  ],
};

test("a crate is built with its own dev-dependencies, and with no other crate's", () => {
  assert.deepEqual(builtWith(WORKSPACE, "purlis-core"), [
    "crates/fake-forge",
    "crates/generator",
    "crates/purlis-core",
    "crates/skills",
    "crates/unicode",
  ]);
});

test("a crate the workspace does not have is an error, not an empty list", () => {
  assert.throws(() => builtWith(WORKSPACE, "gone"), /no gone/);
});

test("a file outside crates/ that the product compiles in is an embed", () => {
  const text = [
    "pub const CHANGELOG: &str = include_str!(\"../../../CHANGELOG.md\");",
    "const SUPPORTED: &str =",
    "    include_str!(\"../../../tests/fixtures/claude.txt\");",
    "const LOGO: &[u8] = include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../logo.bin\"));",
    "const OWN: &str = include_str!(\"theme/theme.json\");",
  ].join("\n");
  assert.deepEqual(embedsIn("crates/purlis-core/src/news.rs", text), [
    "CHANGELOG.md",
    "tests/fixtures/claude.txt",
    "logo.bin",
  ]);
});

test("a file of another crate that the product compiles in is an embed", () => {
  const text = 'const SHIM: &str = include_str!("../../purlis-cli/src/shim.cjs");';
  assert.deepEqual(embedsIn("crates/purlis-core/src/a.rs", text), ["crates/purlis-cli/src/shim.cjs"]);
});

test("a module taken from outside the crate by its path is built with it, a test's too", () => {
  const text = [
    '#[path = "../../../../operator/tests/app_key/mod.rs"]',
    "mod app_key;",
    '#[path = "../support/mod.rs"]',
    "mod support;",
    "// The words below are read, not built.",
    'const WORDS: &str = r##"#[path = "../../../../docs/a.rs"]"##;',
  ].join("\n");
  assert.deepEqual(modulesIn("crates/purlis-core/tests/it/a.rs", text), [
    "operator/tests/app_key/mod.rs",
  ]);
});

test("a module taken from another crate by its path is built with it", () => {
  const text = '#[path = "../../purlis-cli/src/shared.rs"]\nmod shared;';
  assert.deepEqual(modulesIn("crates/purlis-core/src/a.rs", text), ["crates/purlis-cli/src/shared.rs"]);
});

test("a folder outside the crate that its build script names is built into it", () => {
  const script = [
    '    compile("docs", "docs_pages.rs");',
    "    compile_tree(",
    '        "../../app/src-tauri/plugin/",',
    '        "plugin_files.rs",',
    "    );",
    '    compile_tree("../purlis-core/templates", "template_files.rs");',
  ].join("\n");
  assert.deepEqual(generatedFrom("crates/purlis-core", script), ["app/src-tauri/plugin"]);
});

test("what only a test compiles in is no embed", () => {
  const inline = [
    "#[cfg(test)]",
    "pub(crate) fn version_one() -> &'static str {",
    "    include_str!(\"../../../tests/one.json\")",
    "}",
    "",
    "/// Shipped, below a test's item.",
    "const SHIPPED: &str = include_str!(\"../../../shipped.txt\");",
    "",
    "#[cfg(test)]",
    "mod tests {",
    "    const READ: &str = include_str!(\"../../../docs/read.md\");",
    "}",
  ].join("\n");
  assert.deepEqual(embedsIn("crates/purlis-core/src/a.rs", inline), ["shipped.txt"]);
  const read = 'const C: &str = include_str!("../../../../a.css");';
  for (const path of ["src/theme/tests.rs", "src/theme/parts_tests.rs", "src/a_tests/b.rs", "tests/it/a.rs"])
    assert.deepEqual(embedsIn(`crates/purlis-core/${path}`, read), [], path);
});

test("a test's item is known by a cfg that needs `test`, and by no other", () => {
  const under = (cfg) =>
    embedsIn("crates/purlis-core/src/a.rs", `#[cfg(${cfg})]\nmod a {\n    include_str!("../../../x.txt")\n}`);
  for (const cfg of ["test", "all(test, unix)", "all(unix, test)", 'all(test, any(target_os = "linux", unix))'])
    assert.deepEqual(under(cfg), [], cfg);
  for (const cfg of ["unix", "not(test)", "any(unix, test)", 'all(not(test), feature = "a")'])
    assert.deepEqual(under(cfg), ["x.txt"], cfg);
});

const FILTER = ["crates/skills/**", "!crates/*/tests/**", "crates/purlis-core/**", "Cargo.lock"];

test("a crate the filter leaves out is missing, and one it lists is not", () => {
  const files = ["crates/skills/src/lib.rs", "crates/unicode/Cargo.toml", "crates/unicode/src/lib.rs"];
  assert.deepEqual(
    missing({ filter: FILTER, crates: ["crates/skills", "crates/unicode"], files, others: [] }),
    ["crates/unicode/**"],
  );
});

test("a crate the filter lists only in part is missing", () => {
  assert.deepEqual(
    missing({
      filter: ["crates/skills/src/**"],
      crates: ["crates/skills"],
      files: ["crates/skills/src/lib.rs", "crates/skills/Cargo.toml"],
      others: [],
    }),
    ["crates/skills/**"],
  );
});

test("another crate's own tests are not asked for, since purlis-core does not build them", () => {
  const files = ["crates/skills/src/lib.rs", "crates/skills/tests/it/main.rs"];
  assert.deepEqual(missing({ filter: FILTER, crates: ["crates/skills"], files, others: [] }), []);
});

test("purlis-core's own tests are asked for", () => {
  const files = ["crates/purlis-core/src/lib.rs", "crates/purlis-core/tests/it/main.rs"];
  const filter = ["crates/purlis-core/**", "!crates/*/tests/**"];
  assert.deepEqual(missing({ filter, crates: ["crates/purlis-core"], files, others: [] }), [
    "crates/purlis-core/**",
  ]);
});

test("a file outside crates/ that the filter leaves out is missing by its name", () => {
  assert.deepEqual(
    missing({ filter: FILTER, crates: [], files: [], others: ["Cargo.lock", "Cargo.toml"] }),
    ["Cargo.toml"],
  );
});

test("a folder outside crates/ that the filter leaves out in part is missing once, whole", () => {
  const files = ["app/plugin/a.json", "app/plugin/skills/b.md", "app/plugin/tests/c.md"];
  const asked = (filter) =>
    missing({ filter, crates: [], folders: ["app/plugin"], files, others: [] });
  assert.deepEqual(asked(FILTER), ["app/plugin/**"]);
  assert.deepEqual(asked(["app/plugin/**", "!app/plugin/tests/**"]), ["app/plugin/**"]);
  assert.deepEqual(asked(["app/plugin/**"]), []);
});

test("a workflow with no filter that can be read is an error, not a pass", () => {
  assert.throws(() => missing({ filter: null, crates: [], files: [], others: [] }), /no pull_request paths/);
});

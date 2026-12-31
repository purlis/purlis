// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// No release build carries a crate's test-only feature (#2216). Run with `node --test tools/`.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

import {
  CANARY,
  NEVER_SHIPPED,
  SHIPPING_WORKFLOWS,
  TAURI_PROJECT,
  TEST_ONLY,
  TEST_ONLY_CRATES,
  annotations,
  builds,
  canarySees,
  crateAnnotations,
  dependents,
  enablers,
  listErrors,
  notInTheGraph,
  testOnlyCrateErrors,
  tauriConfigFeatures,
  NOT_SHIPPING,
  workflowErrors,
} from "./release-features.mjs";

// Written by hand, in the shape `cargo tree --prefix depth -i purlis-session-protocol -e
// normal,build,features -p purlis-cli` printed on 2026-10-17 (paths shortened to `/w`): one
// as on main, and one with `purlis-host`'s `[dependencies]` line asking for `any-stream`.
const clean = [
  "0purlis-session-protocol v0.4.2 (/w/crates/session-protocol)",
  '1purlis-session-protocol feature "default"',
  "2purlis-core v0.4.2 (/w/crates/purlis-core)",
  '3purlis-core feature "default"',
  "4purlis-cli v0.4.2 (/w/crates/purlis-cli)",
  '5purlis-cli feature "default" (command-line)',
  "2purlis-host v0.4.2 (/w/crates/host)",
  '3purlis-host feature "default"',
  "4purlis-cli v0.4.2 (/w/crates/purlis-cli) (*)",
].join("\n");

const fromADependencyLine = [
  "0purlis-session-protocol v0.4.2 (/w/crates/session-protocol)",
  '1purlis-session-protocol feature "any-stream"',
  "2purlis-host v0.4.2 (/w/crates/host)",
  '3purlis-host feature "default"',
  "4purlis-cli v0.4.2 (/w/crates/purlis-cli)",
  '5purlis-cli feature "default" (command-line)',
  "4purlis-core v0.4.2 (/w/crates/purlis-core)",
  '5purlis-core feature "default"',
  "6purlis-cli v0.4.2 (/w/crates/purlis-cli) (*)",
  '1purlis-session-protocol feature "default"',
  "2purlis-core v0.4.2 (/w/crates/purlis-core) (*)",
  "2purlis-host v0.4.2 (/w/crates/host) (*)",
].join("\n");

const FEATURE = { crate: "purlis-session-protocol", feature: "any-stream" };

// `purlis-core`'s `specta` ships: the app's release build turns it on to export the Repos
// view's model from core's own types (D28.1, #8131). So it is in neither list, and a build that
// leaves it out (the `purlis` CLI's) is not refused for it either.
test("purlis-core's specta feature ships, so it is neither test-only nor never shipped", () => {
  const listed = [...TEST_ONLY, ...NEVER_SHIPPED].filter(
    ({ crate, feature }) => crate === "purlis-core" && feature === "specta",
  );
  assert.deepEqual(listed, []);
  const manifest = readFileSync(new URL("../crates/purlis-core/Cargo.toml", import.meta.url), "utf8");
  assert.match(manifest, /^specta = \["dep:specta"\]$/m, "the feature is declared, so this pins a real one");
  const app = readFileSync(new URL("../app/src-tauri/Cargo.toml", import.meta.url), "utf8");
  assert.match(app, /^purlis-core = \{ workspace = true, features = \["specta", "window-press"\] \}$/m);
});

// `purlis-core`'s `window-press` ships in the app alone: the window's accept press is the one
// writer of the person's lock acceptances (#9449). So it is in neither list, and no manifest
// but the app's names it (the Rust test
// `crates/purlis-core/tests/it/lock_acceptances_are_written_by_the_window_alone.rs` reads every
// spelling Cargo takes; this pins the line the app ships with).
test("purlis-core's window-press feature ships, and only the app turns it on", () => {
  const listed = [...TEST_ONLY, ...NEVER_SHIPPED].filter(
    ({ crate, feature }) => crate === "purlis-core" && feature === "window-press",
  );
  assert.deepEqual(listed, []);
  const core = readFileSync(new URL("../crates/purlis-core/Cargo.toml", import.meta.url), "utf8");
  assert.match(core, /^window-press = \[\]$/m, "the feature is declared, so this pins a real one");
  const root = new URL("../", import.meta.url);
  const manifests = ["Cargo.toml"];
  for (const top of ["crates", "app", "operator", "tools"]) {
    for (const entry of readdirSync(new URL(`${top}/`, root), { recursive: true })) {
      const path = `${top}/${entry}`.replaceAll("\\", "/");
      if (path.endsWith("/Cargo.toml") && !/\/(target|node_modules|vendor)\//.test(path)) {
        manifests.push(path);
      }
    }
  }
  assert.ok(manifests.includes("app/src-tauri/Cargo.toml"), "the walk reads the app's manifest");
  assert.ok(manifests.includes("crates/purlis-cli/Cargo.toml"), "the walk reads the CLI's manifest");
  const naming = manifests
    .filter((path) => path !== "crates/purlis-core/Cargo.toml")
    .filter((path) =>
      readFileSync(new URL(path, root), "utf8")
        .split("\n")
        .some((line) => !line.trimStart().startsWith("#") && line.includes("window-press")),
    );
  assert.deepEqual(naming, ["app/src-tauri/Cargo.toml"]);
});

test("a release build without the feature has nothing to name", () => {
  assert.deepEqual(enablers(clean, FEATURE), []);
});

test("a dependency line that asks for the feature names its crate, and the crate further up", () => {
  assert.deepEqual(enablers(fromADependencyLine, FEATURE), [
    { name: "purlis-host", via: null, askedBy: ["purlis-cli"] },
  ]);
});

test("a feature of another crate that turns it on names that crate, its feature and who asked", () => {
  const tree = [
    "0purlis-session-protocol v0.4.2 (/w/crates/session-protocol)",
    '1purlis-session-protocol feature "any-stream"',
    '2purlis-core feature "serve"',
    '3purlis-core feature "default"',
    "4purlis-cli v0.4.2 (/w/crates/purlis-cli)",
    '5purlis-cli feature "default" (command-line)',
  ].join("\n");
  assert.deepEqual(enablers(tree, FEATURE), [
    { name: "purlis-core", via: "serve", askedBy: ["purlis-core feature `default`", "purlis-cli"] },
  ]);
});

test("output of another shape is an error, not an empty answer", () => {
  assert.throws(() => enablers("", FEATURE), /not rooted at purlis-session-protocol/);
  assert.throws(() => enablers("purlis-session-protocol v0.4.2 (/w)\n└── x", FEATURE), /cannot read/);
  assert.throws(() => enablers("0purlis-session-protocol v0.4.2 (/w)\n1purlis-host v0.4.2 (/w)", FEATURE), /no feature node/);
  assert.throws(() => enablers("0purlis-core v0.4.2 (/w)\n1purlis-core feature \"default\"", FEATURE), /not rooted/);
});

test("each crate that turns it on is an error on its own manifest, naming who asked", () => {
  const manifests = new Map([
    ["purlis-host", "/w/crates/host/Cargo.toml"],
    ["purlis-core", "/w/crates/purlis-core/Cargo.toml"],
  ]);
  const found = [
    { name: "purlis-host", via: null, askedBy: ["purlis-cli"] },
    { name: "purlis-core", via: "serve", askedBy: [] },
  ];
  assert.deepEqual(annotations({ found, test: FEATURE, build: "the build at x.yml:3 (purlis-cli)", manifests, root: "/w" }), [
    "::error file=crates/host/Cargo.toml,title=test-only feature in a release build::" +
      "purlis-host turns on purlis-session-protocol's `any-stream` in its [dependencies] (asked for by purlis-cli), " +
      "so the build at x.yml:3 (purlis-cli) carries it. Ask for it from [dev-dependencies] only.",
    "::error file=crates/purlis-core/Cargo.toml,title=test-only feature in a release build::" +
      "purlis-core turns on purlis-session-protocol's `any-stream` from its feature `serve`, " +
      "so the build at x.yml:3 (purlis-cli) carries it. Ask for it from [dev-dependencies] only.",
  ]);
});

/** The one build a single `run:` line makes. */
function one(line) {
  const found = builds(`      - run: ${line}`);
  assert.equal(found.length, 1, JSON.stringify(found));
  return found[0];
}

test("a cargo build's packages are read in each spelling Cargo takes", () => {
  const read = { line: 1, manifest: "Cargo.toml", packages: ["a", "b", "c", "d"] };
  assert.deepEqual(one('cargo auditable build --profile "$PROFILE" --locked -p a --package b -pc --package=d'), read);
  assert.deepEqual(one("CARGO_TARGET_DIR=t cargo +1.99.1 build --release --target=x86_64 -p a -p b -p c -p d"), read);
  assert.deepEqual(one("cargo build --release --locked --manifest-path operator/Cargo.toml"), {
    line: 1, manifest: "operator/Cargo.toml", packages: [],
  });
});

test("a build line that goes on past a backslash is read whole", () => {
  const found = builds(["      run: |", "        cargo build --locked \\", "          -p a \\", "          -p b"].join("\n"));
  assert.deepEqual(found, [{ line: 2, manifest: "Cargo.toml", packages: ["a", "b"] }]);
});

test("a feature flag on a cargo build is an error", () => {
  for (const flags of ["--features x", "--features=x", "-F x", "-Fx", "--all-features", "--no-default-features"]) {
    assert.match(one(`cargo build -p a ${flags}`).error, /feature flag/, flags);
  }
});

test("a cargo build this check cannot read whole is an error", () => {
  assert.match(one("cargo build --locked").error, /default members/);
  assert.match(one("cargo build --workspace").error, /not a flag this check reads/);
  assert.match(one("cargo build -p a --exclude b").error, /not a flag this check reads/);
  assert.match(one("cargo build -p a 2>&1 | tail").error, /not a flag this check reads/);
  assert.match(one("cargo build -p").error, /has no value/);
  assert.match(one("(cd x && cargo build -p a)").error, /after other words/);
  assert.match(one("cargo install --locked --path crates/purlis-cli").error, /from a path/);
});

test("installing a published tool is not a build of this repository's, and comments are skipped", () => {
  assert.deepEqual(builds("      run: cargo install --locked cargo-auditable --version 0.7.6"), []);
  assert.deepEqual(builds("      # `cargo build -p x` once made this"), []);
});

test("a tauri build is the app's crate, plus what it passes Cargo after --", () => {
  const app = `${TAURI_PROJECT}/Cargo.toml`;
  assert.deepEqual(
    one('npx tauri build --config src-tauri/tauri.build.conf.json --bundles ${{ matrix.bundles }},${{ matrix.extra }} --runner "$R" -- --profile "$PROFILE"'),
    { line: 1, manifest: app, packages: [] },
  );
  assert.deepEqual(one("npx tauri build --debug --no-bundle -- -p fake-harness"), { line: 1, manifest: app, packages: ["fake-harness"] });
});

test("a feature flag on a tauri build, or a flag it does not read, is an error", () => {
  assert.match(one("npx tauri build --features e2e").error, /feature flag/);
  assert.match(one("npx tauri build -f e2e").error, /feature flag/);
  assert.match(one("npx tauri build -- --features e2e").error, /feature flag/);
  assert.match(one("npx tauri build --something").error, /not a flag this check reads/);
  assert.match(one("npm run tauri build").error, /not a tauri build this check reads/);
});

test("build.features in a Tauri config is read", () => {
  assert.deepEqual(tauriConfigFeatures({ build: { beforeBuildCommand: "x" } }), []);
  assert.deepEqual(tauriConfigFeatures({ build: { features: ["e2e"] } }), ["e2e"]);
});

test("the shipping workflows' builds, as read, one by one", () => {
  const read = Object.fromEntries(
    SHIPPING_WORKFLOWS.map((w) => [
      w,
      builds(readFileSync(new URL(`../.github/workflows/${w}`, import.meta.url), "utf8")).map(({ line, ...b }) => b),
    ]),
  );
  const app = { manifest: `${TAURI_PROJECT}/Cargo.toml`, packages: [] };
  assert.deepEqual(read, {
    "release.yml": [
      // `build`'s one cargo run, Tauri's: the app, the command line and the extensions, one
      // feature set (R1, #7380).
      { manifest: `${TAURI_PROJECT}/Cargo.toml`, packages: ["purlis-app", "purlis-cli", "persona-statistics"] },
      // `build-signer`: `cargo build --release -p release-manifest --bin sign-updater-archive`,
      // the signer `sign-macos` runs over the macOS updater archive with the updater's key (ADR
      // 0042, amended 2026-11-25).
      { manifest: "Cargo.toml", packages: ["release-manifest"] },
      // `cargo run --release -p release-manifest --bin sign-runner-image`: signs the runner
      // image's line with the updater's key (#2749).
      { manifest: "Cargo.toml", packages: ["release-manifest"] },
      // `sign-runner-image --dev-lane`: signs the dev-lane image's line as that (#9610).
      { manifest: "Cargo.toml", packages: ["release-manifest"] },
      // `runner-binary-aarch64`: the purlis a Linux aarch64 machine reached over SSH runs; the
      // other two runner platforms' are `build`'s own (#723).
      { manifest: "Cargo.toml", packages: ["purlis-cli"] },
      // `cargo build --release -p release-manifest --bin sign-runner-binary`: the signer
      // `runner-binaries` runs over each of them with the updater's key (#723).
      { manifest: "Cargo.toml", packages: ["release-manifest"] },
      // `cargo run --release -p release-manifest`: the tool that writes the update manifests.
      { manifest: "Cargo.toml", packages: ["release-manifest"] },
    ],
    "runner-image.yml": [{ manifest: "Cargo.toml", packages: ["purlis-cli"] }],
    "operator-image.yml": [{ manifest: "operator/Cargo.toml", packages: [] }],
  });
});

test("a compiling cargo subcommand this check does not know is an error, not skipped", () => {
  assert.match(one("cargo zigbuild --release -p a").error, /`cargo zigbuild` is not a subcommand this check knows/);
  assert.match(one("cargo auditable zigbuild -p a").error, /`cargo zigbuild` is not a subcommand this check knows/);
  assert.match(one("cargo +1.99.1 xtask dist").error, /`cargo xtask` is not a subcommand this check knows/);
  assert.match(one('notes=$(cargo dist build -p a)').error, /`cargo dist` is not a subcommand this check knows/);
});

test("cargo's subcommands that make nothing someone is given are not builds", () => {
  for (const line of [
    "cargo run --locked --quiet -p changelog -- \"$VERSION\" CHANGELOG.md",
    'if ! notes=$(cargo run --locked --quiet -p changelog -- "$VERSION" CHANGELOG.md 2>&1); then',
    "cargo test --locked",
    "cargo clippy --locked --all-targets",
    "cargo fmt --check",
    "cargo deny --all-features --config ../deny.toml check",
    "cargo audit bin dist/purlis",
    "cargo metadata --format-version 1",
    "cargo tree -e features",
    "cargo --version",
  ]) {
    assert.deepEqual(builds(`      - run: ${line}`), [], line);
  }
});

test("cargo called through a variable or by path is an error", () => {
  assert.match(one('"$CARGO" build -p a').error, /through a variable/);
  assert.match(one("$CARGO build -p a").error, /through a variable/);
  assert.match(one("${CARGO} auditable build -p a").error, /through a variable/);
  assert.match(one("~/.cargo/bin/cargo build -p a").error, /by path/);
  assert.match(one('"$HOME/.cargo/bin/cargo" zigbuild -p a').error, /by path/);
});

test("a workflow that builds is shipping or not shipping, never neither", () => {
  for (const text of [
    "      - run: cargo build --locked -p a",
    "      - run: npx tauri build",
    "      - run: cargo zigbuild -p a",
    "      - uses: tauri-apps/tauri-action@0123456789abcdef0123456789abcdef01234567 # v0",
  ]) {
    assert.deepEqual(workflowErrors([{ name: "new.yml", text }]).map((e) => e.name), ["new.yml"], text);
    assert.match(workflowErrors([{ name: "new.yml", text }])[0].error, /neither SHIPPING_WORKFLOWS nor NOT_SHIPPING/);
    assert.deepEqual(workflowErrors([{ name: SHIPPING_WORKFLOWS[0], text }]), [], text);
  }
  for (const text of ["      - run: cargo build --locked -p a", "      - run: npx tauri build"]) {
    assert.deepEqual(workflowErrors([{ name: Object.keys(NOT_SHIPPING)[0], text }]), [], text);
  }
  assert.deepEqual(workflowErrors([{ name: "docs.yml", text: "      - run: cargo run -p changelog" }]), []);
});

test("each workflow that does not ship says why", () => {
  for (const [name, why] of Object.entries(NOT_SHIPPING)) {
    assert.ok(why.length > 20, name);
    assert.ok(!SHIPPING_WORKFLOWS.includes(name), name);
  }
});

test("a workflow listed as not shipping that publishes is an error", () => {
  const listed = Object.keys(NOT_SHIPPING)[0];
  for (const publish of [
    "      - run: gh release create v1 dist/*",
    "      - uses: docker/build-push-action@0123456789abcdef0123456789abcdef01234567 # v7",
    "    permissions:\n      packages: write",
    "      - run: docker push ghcr.io/purlis/purlis-runner:main",
    "      - run: docker push localhost.example.com:5000/a:b",
    "      - run: podman push \"$IMAGE\"",
  ]) {
    const [found] = workflowErrors([{ name: listed, text: `${publish}\n      - run: cargo build -p a` }]);
    assert.equal(found?.name, listed, publish);
    assert.match(found.error, /publishes/);
  }
  assert.deepEqual(workflowErrors([{ name: listed, text: "      # gh release create v1\n      - run: cargo build -p a" }]), []);
});

test("a job that only calls a shipping workflow is that workflow's publish, and the caller's own jobs are still read", () => {
  const listed = Object.keys(NOT_SHIPPING)[0];
  const call = (target) =>
    [
      "jobs:",
      "  checks:",
      "    runs-on: ubuntu-24.04",
      "    steps:",
      "      - run: cargo build -p a",
      "  image:",
      "    needs: checks",
      "    permissions:",
      "      packages: write",
      `    uses: ./.github/workflows/${target}`,
    ].join("\n");
  assert.deepEqual(workflowErrors([{ name: listed, text: call("operator-image.yml") }]), []);
  // A call to a workflow nobody checks as shipping is still this one's publish.
  const [found] = workflowErrors([{ name: listed, text: call("stories.yml") }]);
  assert.match(found?.error ?? "", /publishes/);
  // And a publish in another job of the caller is still found.
  const both = `${call("operator-image.yml")}\n  push:\n    steps:\n      - run: docker push ghcr.io/purlis/x:y`;
  assert.match(workflowErrors([{ name: listed, text: both }])[0]?.error ?? "", /publishes/);
});

test("a push to a registry on the job's own loopback publishes nothing", () => {
  const listed = Object.keys(NOT_SHIPPING)[0];
  for (const push of [
    "      - run: docker push localhost:5000/purlis-runner-parity:candidate",
    "      - run: podman push 127.0.0.1:5000/a:b",
  ]) {
    assert.deepEqual(workflowErrors([{ name: listed, text: `${push}\n      - run: cargo build -p a` }]), [], push);
  }
});

test("a build whose only output is a cache in the Actions cache publishes nothing, and any other output or cache does", () => {
  const listed = Object.keys(NOT_SHIPPING)[0];
  const step = (...inputs) =>
    [
      "      - name: The apt layer",
      "        uses: docker/build-push-action@0123456789abcdef0123456789abcdef01234567 # v7",
      "        with:",
      "          file: runner-image/Dockerfile",
      ...inputs.map((i) => `          ${i}`),
      "      - run: cargo build -p a",
    ].join("\n");
  const gha = "cache-to: type=gha,mode=min,scope=x,ignore-error=true";
  const onMain = "cache-to: ${{ github.ref == 'refs/heads/main' && format('type=gha,mode=min,scope=x-{0}', runner.arch) || '' }}";
  for (const text of [
    step("outputs: type=cacheonly", "cache-from: type=gha,scope=x", gha),
    step("outputs: type=cacheonly", onMain),
    step("outputs: type=cacheonly"),
  ]) {
    assert.deepEqual(workflowErrors([{ name: listed, text }]), [], text);
  }
  for (const text of [
    step("outputs: type=cacheonly", "cache-to: type=registry,ref=ghcr.io/purlis/cache"),
    step("outputs: type=cacheonly", "cache-to: |\n            type=gha"),
    step("outputs: type=cacheonly", "cache-to: type=gha,url=https://cache.example.com/,mode=max"),
    step("outputs: type=cacheonly", "cache-to: type=gha,scope=x,${{ vars.EXTRA_CACHE }}"),
    step("outputs: type=cacheonly", "cache-to: ${{ format('type=gha,{0}', vars.MORE) }}"),
    step("outputs: type=cacheonly", gha, "push: true"),
    step("outputs: type=registry", gha),
    step(gha),
    `${step("outputs: type=cacheonly", gha)}\n      - run: docker push ghcr.io/purlis/x:y`,
  ]) {
    assert.match(workflowErrors([{ name: listed, text }])[0]?.error ?? "", /publishes/, text);
  }
});

test("cargo run or test with a release profile is a build, never skipped", () => {
  assert.deepEqual(one("cargo run --locked --release -p release-manifest -- --out x"), {
    line: 1, manifest: "Cargo.toml", packages: ["release-manifest"],
  });
  assert.deepEqual(one("cargo r -r -p a"), { line: 1, manifest: "Cargo.toml", packages: ["a"] });
  assert.deepEqual(one("cargo run --profile dev-release -p a"), { line: 1, manifest: "Cargo.toml", packages: ["a"] });
  assert.match(one("cargo test --release -p a").error, /test build/);
  assert.match(one("cargo t --profile=x -p a").error, /test build/);
  assert.match(one("cargo test --no-run -p a").error, /test build/);
  assert.deepEqual(builds('      - run: notes=$(cargo run --locked --quiet -p changelog -- "$VERSION" CHANGELOG.md)'), []);
});

test("cargo inside a quoted command, a plugin's own binary or cargo.exe is a build this check cannot read", () => {
  assert.match(one("sh -c 'cargo build --release -p a'").error, /after other words/);
  assert.match(one('bash -c "cargo build -p a"').error, /after other words/);
  assert.match(one("cargo-zigbuild build -p a").error, /plugin/);
  assert.match(one("cd x && cargo-auditable auditable build -p a").error, /plugin/);
  assert.match(one("cargo.exe build -p a").error, /by path/);
  assert.deepEqual(builds("      - name: cargo-auditable"), []);
  assert.deepEqual(builds("      - run: cargo install --locked cargo-auditable --version \"$CARGO_AUDITABLE_VERSION\""), []);
});

test("cargo through any variable expansion, or a variable named for cargo, is an error", () => {
  assert.match(one("${CARGO:-cargo} build -p a").error, /through a variable/);
  assert.match(one('"$CARGO" zigbuild -p a').error, /through a variable/);
  assert.match(one("$cargo nextest run").error, /through a variable/);
  assert.match(one("cd x && $MY_CARGO xtask dist").error, /through a variable/);
});

test("every workflow today that ships a build is listed", () => {
  const dir = new URL("../.github/workflows/", import.meta.url);
  const workflows = readdirSync(dir)
    .filter((f) => /\.ya?ml$/.test(f))
    .map((name) => ({ name, text: readFileSync(new URL(name, dir), "utf8") }));
  assert.ok(workflows.length > SHIPPING_WORKFLOWS.length);
  assert.deepEqual(workflowErrors(workflows), []);
});

// What `cargo metadata --no-deps` says of the workspace's packages, cut to what `listErrors`
// reads: each package's name and its features.
const workspace = [
  { name: "purlis-session-protocol", features: { "any-stream": [], bench: ["tokio/rt-multi-thread"] } },
  { name: "purlis-core", features: { fenced: [], "test-support": ["e2e-clock"], "e2e-clock": [] } },
  { name: "purlis-host", features: { "test-support": [] } },
  { name: "purlis-skills", features: { "test-support": [] } },
  { name: "purlis-terminal", features: { "test-support": [] } },
  { name: "purlis-usage-data", features: { "test-support": [] } },
  { name: "purlis-app", features: { e2e: ["purlis-core/fenced"] } },
  { name: "purlis-cli", features: {} },
];

test("every test-support feature in the workspace is listed as test-only, each with a canary", () => {
  assert.deepEqual(listErrors(workspace), []);
  for (const { crate, feature } of TEST_ONLY) {
    assert.ok(CANARY[`${crate}/${feature}`], `${crate}/${feature} has no canary`);
  }
});

test("a test-support feature the list leaves out is an error, not a feature the resolver alone keeps out", () => {
  const withANewOne = [...workspace, { name: "purlis-browser-engine", features: { "test-support": [] } }];
  assert.deepEqual(listErrors(withANewOne), [
    "purlis-browser-engine/test-support is a test-only feature TEST_ONLY does not list: list it, with a CANARY",
  ]);
});

test("a listed feature no package has any more, or one with no canary, is an error", () => {
  const gone = workspace.filter((p) => p.name !== "purlis-skills");
  assert.deepEqual(listErrors(gone), ["TEST_ONLY lists purlis-skills/test-support, and no package of the workspace has it"]);
  const unwatched = [...TEST_ONLY, { crate: "purlis-cli", feature: "test-support" }];
  const withIt = workspace.map((p) => (p.name === "purlis-cli" ? { ...p, features: { "test-support": [] } } : p));
  assert.deepEqual(listErrors(withIt, unwatched), ["TEST_ONLY lists purlis-cli/test-support with no CANARY to show this check still sees it"]);
});

test("a build whose graph has no crate of the list is told apart from cargo failing", () => {
  // As cargo 1.100 printed it for `cargo tree -i tauri -p release-manifest`, on 2026-11-29.
  const absent = "error: package ID specification `tauri` did not match any packages\n\nhelp: a package with a similar name exists: `tar`\n";
  assert.equal(notInTheGraph(absent, "tauri"), true);
  assert.equal(notInTheGraph(absent, "purlis-core"), false);
  assert.equal(notInTheGraph("error: failed to parse lock file\n", "tauri"), false);
});

test("a release build that turns on Tauri's Web Inspector is an error on the manifest that did, directly or through a feature", () => {
  const [devtools] = NEVER_SHIPPED;
  assert.deepEqual([devtools.crate, devtools.feature], ["tauri", "devtools"]);
  assert.deepEqual(devtools.canary, { package: "purlis-app", features: ["inspect"] });
  const manifests = new Map([["purlis-app", "/w/app/src-tauri/Cargo.toml"]]);
  // `purlis-app`'s [dependencies] asking Tauri for it, and a default feature that does.
  const direct = [
    "0tauri v2.9.0",
    '1tauri feature "devtools"',
    "2purlis-app v0.4.2 (/w/app/src-tauri)",
    '1tauri feature "default"',
    "2purlis-app v0.4.2 (/w/app/src-tauri) (*)",
  ].join("\n");
  const byDefault = [
    "0tauri v2.9.0",
    '1tauri feature "devtools"',
    '2purlis-app feature "x"',
    '3purlis-app feature "default" (command-line)',
    '1tauri feature "default"',
    "2purlis-app v0.4.2 (/w/app/src-tauri)",
  ].join("\n");
  const said = (tree) =>
    annotations({ found: enablers(tree, devtools), test: devtools, build: "the build at release.yml:9 (purlis-app)", manifests, root: "/w" });
  assert.deepEqual(said(direct), [
    "::error file=app/src-tauri/Cargo.toml,title=a feature that never ships in a release build::" +
      "purlis-app turns on tauri's `devtools` in its [dependencies], so the build at release.yml:9 (purlis-app) carries it. " +
      "Turn it on only from a feature no release build names, as purlis-app's `inspect` does.",
  ]);
  assert.match(said(byDefault)[0], /purlis-app turns on tauri's `devtools` from its feature `x` \(asked for by purlis-app feature `default`\)/);
});

test("a release build that turns on any listed test-only feature is an error on the manifest that did", () => {
  const manifests = new Map([["purlis-cli", "/w/crates/purlis-cli/Cargo.toml"]]);
  for (const test of TEST_ONLY) {
    // `purlis-cli`'s [dependencies] asking for the feature, as `cargo tree -i` prints it.
    const tree = [
      `0${test.crate} v0.4.2 (/w/crates/x)`,
      `1${test.crate} feature "${test.feature}"`,
      "2purlis-cli v0.4.2 (/w/crates/purlis-cli)",
      '3purlis-cli feature "default" (command-line)',
      `1${test.crate} feature "default"`,
      "2purlis-cli v0.4.2 (/w/crates/purlis-cli) (*)",
    ].join("\n");
    const found = enablers(tree, test);
    assert.deepEqual(found, [{ name: "purlis-cli", via: null, askedBy: [] }], test.feature);
    assert.deepEqual(annotations({ found, test, build: "the build at release.yml:9 (purlis-cli)", manifests, root: "/w" }), [
      "::error file=crates/purlis-cli/Cargo.toml,title=test-only feature in a release build::" +
        `purlis-cli turns on ${test.crate}'s \`${test.feature}\` in its [dependencies], ` +
        "so the build at release.yml:9 (purlis-cli) carries it. Ask for it from [dev-dependencies] only.",
    ]);
  }
});

test("a canary sees a feature its tests turn on through another feature of the same crate", () => {
  // `purlis-core/e2e-clock`, which `purlis-core/test-support` implies, as `cargo tree` inverts it
  // for purlis-cli's build with its dev-dependencies.
  const tree = [
    "0purlis-core v0.5.2 (/w/crates/purlis-core)",
    '1purlis-core feature "e2e-clock"',
    '2purlis-core feature "test-support"',
    "3purlis-cli v0.5.2 (/w/crates/purlis-cli) (*)",
    '1purlis-core feature "default"',
  ].join("\n");
  const seen = enablers(tree, { crate: "purlis-core", feature: "e2e-clock" });
  assert.equal(canarySees(seen, "purlis-cli", "purlis-core"), true);
  assert.equal(canarySees(seen, "purlis-app", "purlis-core"), false);
  assert.equal(canarySees(enablers(tree, { crate: "purlis-core", feature: "default" }), "purlis-cli", "purlis-core"), false);
  // Through another crate's feature, it is not the canary's tests that turn it on.
  const viaAnother = [
    "0purlis-core v0.5.2 (/w/crates/purlis-core)",
    '1purlis-core feature "e2e-clock"',
    '2purlis-skills feature "test-support"',
    "3purlis-cli v0.5.2 (/w/crates/purlis-cli)",
  ].join("\n");
  assert.equal(canarySees(enablers(viaAnother, { crate: "purlis-core", feature: "e2e-clock" }), "purlis-cli", "purlis-core"), false);
});

// `cargo tree --prefix depth -i fake-forge -e normal,build,dev -p purlis-core`, as it printed on
// 2026-12-03 (paths shortened to `/w`): purlis-core's tests ask for the fake forge, and the fake
// forge builds on purlis-core.
const fakeForgeForCoresTests = [
  "0fake-forge v0.5.2 (/w/crates/fake-forge)",
  "1purlis-core v0.5.2 (/w/crates/purlis-core)",
  "2fake-forge v0.5.2 (/w/crates/fake-forge) (*)",
  "2purlis-core v0.5.2 (/w/crates/purlis-core) (*)",
].join("\n");

test("the fake forge and the fixture forge are test-only crates, each with its canary, and publish = false", () => {
  assert.deepEqual(TEST_ONLY_CRATES, [
    { crate: "fake-forge", canary: "purlis-core" },
    { crate: "fixture-forge", canary: "purlis-app" },
  ]);
  assert.deepEqual(dependents(fakeForgeForCoresTests, "fake-forge"), ["purlis-core"]);
  const packages = [
    { name: "purlis-core", publish: [] },
    { name: "fake-forge", publish: [] },
    { name: "fixture-forge", publish: [] },
  ];
  assert.deepEqual(testOnlyCrateErrors(packages), []);
  assert.deepEqual(testOnlyCrateErrors(packages.map((p) => ({ ...p, publish: null }))), [
    "fake-forge is a test-only crate and could be published: give it publish = false",
    "fixture-forge is a test-only crate and could be published: give it publish = false",
  ]);
  assert.deepEqual(testOnlyCrateErrors(packages.filter((p) => p.name !== "fake-forge")), [
    "TEST_ONLY_CRATES lists fake-forge, and no package of the workspace is it",
  ]);
});

test("a release build that depends on the fake forge is an error on the manifest that asks for it", () => {
  // Seeded: `purlis-cli`'s `[dependencies]` names the fake forge, and the CLI's release build is read.
  const seeded = ["0fake-forge v0.5.2 (/w/crates/fake-forge)", "1purlis-cli v0.5.2 (/w/crates/purlis-cli)"].join("\n");
  const found = dependents(seeded, "fake-forge");
  assert.deepEqual(found, ["purlis-cli"]);
  assert.deepEqual(
    crateAnnotations({
      found,
      crate: "fake-forge",
      build: "the build at .github/workflows/release.yml:9 (purlis-cli)",
      manifests: new Map([["purlis-cli", "/w/crates/purlis-cli/Cargo.toml"]]),
      root: "/w",
    }),
    [
      "::error file=crates/purlis-cli/Cargo.toml,title=a test-only crate in a release build::purlis-cli depends on fake-forge, " +
        "a crate only tests may build, so the build at .github/workflows/release.yml:9 (purlis-cli) carries it. " +
        "Ask for it from [dev-dependencies] only.",
    ],
  );
});

test("a build that holds the fake forge only on a dev edge prints nothing and depends on none; a tree of another root throws", () => {
  assert.deepEqual(dependents("", "fake-forge"), []);
  assert.throws(() => dependents("0purlis-core v0.5.2 (/w/crates/purlis-core)", "fake-forge"), /not rooted at fake-forge/);
});

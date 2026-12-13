// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  SERVED_FORGE_VARIABLE,
  THE_RUNS_SERVED_FORGE,
  THE_RUNS_TREE,
  theRunsEnvironment,
} from "./harness.js";
import { gitConfigForServed, servedAt } from "./servedForge.js";

/**
 * The scenario's half of the served forge (#9501), checked here because the spec that uses it
 * first runs in CI: a spelling the app or the server does not read would send the window's calls
 * to the recording, for a reason nobody could see.
 */

const here = dirname(fileURLToPath(import.meta.url));
const source = (...path: string[]) => readFileSync(join(here, "..", "..", ...path), "utf8");

describe("the run's served forge", () => {
  it("is named by the variable the e2e build reads, in every launcher's environment", () => {
    expect(source("app", "src-tauri", "src", "e2eforge.rs")).toContain(
      `const SERVED_FORGE: &str = "${SERVED_FORGE_VARIABLE}";`,
    );
    expect(theRunsEnvironment(join(THE_RUNS_TREE, "plane"))[SERVED_FORGE_VARIABLE]).toBe(
      THE_RUNS_SERVED_FORGE,
    );
  });

  it("is started with the flags fake-harness takes, and controlled where the server listens", () => {
    const harness = source("crates", "fake-harness", "src", "main.rs");
    expect(harness).toContain("serve_forge: Option<PathBuf>");
    expect(harness).toContain("forge_named_in: Option<PathBuf>");
    expect(source("crates", "fake-forge", "src", "serve.rs")).toContain(
      'pub const CONTROL: &str = "/_fake/";',
    );
    expect(servedAt("http://127.0.0.1:9/", "_fake", "ci")).toBe("http://127.0.0.1:9/_fake/ci");
  });

  it("serves a forge's address under its host, as the server reads it", () => {
    expect(servedAt("http://127.0.0.1:9", "api.github.com", "/repos/acme/app/issues")).toBe(
      "http://127.0.0.1:9/api.github.com/repos/acme/app/issues",
    );
  });

  it("sends pushes to github.com and gitlab.com to the server, and leaves the origin read alone", () => {
    expect(gitConfigForServed("http://127.0.0.1:9/")).toBe(
      [
        '[url "http://127.0.0.1:9/github.com/"]',
        "\tpushInsteadOf = https://github.com/",
        '[url "http://127.0.0.1:9/gitlab.com/"]',
        "\tpushInsteadOf = https://gitlab.com/",
        "",
      ].join("\n"),
    );
  });
});

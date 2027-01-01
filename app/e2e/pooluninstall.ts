// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, browser, expect } from "@wdio/globals";
import { dirname, join } from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { ran } from "./poolrunner.js";
import { RAIL, showing, theStepSays } from "./poolsetup.js";

/**
 * **The cluster put back as it was, by the commands purlis shows** (Pool setup's cluster spec):
 * purlis never uninstalls from a cluster, and says under Install's Uninstalling what to run. Those
 * lines are run here as shown, so one that misses something of purlis's fails.
 */

/** The checkout's root: the commands name files from there. */
const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
/** A namespace's end waits for all that is in it. */
const ONE_COMMAND = 180_000;
/** Every kind of thing outside a namespace that the install makes. */
const CLUSTER_WIDE = [
  "customresourcedefinitions",
  "namespaces",
  "clusterroles",
  "clusterrolebindings",
  "validatingadmissionpolicies",
  "validatingadmissionpolicybindings",
].join(",");

const sh = (line: string) =>
  ran(["sh", "-c", `cd "$1" && ${line}`, "sh", ROOT], undefined, ONE_COMMAND);

/**
 * Refuses any cluster but the kind one the job made, named by the run's own kubeconfig: what is
 * here deletes, and kubectl's default is a person's own cluster.
 */
function onlyOnTheJobsCluster(): void {
  const context = process.env.KUBECONFIG
    ? ran(["kubectl", "config", "current-context"]).trim()
    : "";
  if (!context.startsWith("kind-"))
    throw new Error("nothing is uninstalled: KUBECONFIG names no kind cluster this run made");
}

/** What of purlis's is on the cluster, each by its kind and name. */
function purlisHas(): string[] {
  return ran(["kubectl", "get", CLUSTER_WIDE, "--output", "name"])
    .split("\n")
    .filter((name) => name.includes("purlis"));
}

/** Shows step `name` by its button in the rail, once that can be pressed. */
async function goBackTo(name: string, timeout: number): Promise<void> {
  const step = await $(
    `//*[@aria-label="Steps of Pool setup"]//button[.//*[@data-part="name"][normalize-space()="${name}"]]`,
  );
  await step.waitForClickable({ timeout }).catch(async () => {
    throw new Error(`${RAIL} offers no ${name}; ${await showing()} says: ${await theStepSays()}`);
  });
  await step.click();
  await browser.waitUntil(async () => (await showing()) === name, {
    timeout: 30_000,
    interval: 250,
    timeoutMsg: `Pool setup never went back to ${name}`,
  });
}

/** Runs what Install's Uninstalling says to run, and finds nothing of purlis's after it. */
export async function uninstallAsPurlisSays(timeout: number): Promise<void> {
  onlyOnTheJobsCluster();
  // Something to uninstall, seen by the same look that finds nothing after.
  expect(purlisHas()).not.toEqual([]);

  await goBackTo("Install", timeout);
  const fold = await $("aria/Uninstalling");
  await fold.waitForClickable({ timeout: 30_000 }).catch(async () => {
    throw new Error(`Install doesn't say how to uninstall: ${await theStepSays()}`);
  });
  if ((await fold.getAttribute("aria-expanded")) !== "true") await fold.click();
  const commands = await $(
    '//*[@data-scope="disclosure"][@data-part="root"][.//button[normalize-space()="Uninstalling"]]//pre',
  );
  await commands.waitForDisplayed({ timeout: 30_000 });
  const shown = (await commands.getText())
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "");
  expect(shown.length).toBeGreaterThan(0);
  for (const line of shown) {
    expect(line).toMatch(/^kubectl /);
    sh(line);
  }

  expect(purlisHas()).toEqual([]);
}

/**
 * **For an `after`: a cluster a failed try left part way, made bare**, agent-sandbox too, so that
 * the next try installs from the start (#11233). It is no part of what is tested, so what it
 * couldn't do is printed and fails nothing.
 */
export function makeTheClusterBare(): void {
  try {
    onlyOnTheJobsCluster();
  } catch (why) {
    console.warn(String(why));
    return;
  }
  const gone = "--ignore-not-found --timeout=90s";
  const deploy = "operator/deploy";
  for (const line of [
    // A claim's end waits for the operator, so it goes first, while that runs.
    `if kubectl get crd claims.runners.purlis.dev >/dev/null 2>&1; then kubectl delete claims.runners.purlis.dev --all-namespaces --all --timeout=90s; fi`,
    `kubectl delete ${gone} -f ${deploy}/operator.yaml`,
    `kubectl delete namespace ${gone} -l app.kubernetes.io/managed-by=purlis-cluster-operator`,
    `kubectl delete ${gone} -f ${deploy}/crds.yaml`,
    `kubectl delete ${gone} -f ${deploy}/policy.yaml`,
    `kubectl delete ${gone} -f operator/vendor/agent-sandbox/v1.0.6/sandbox-with-extensions.yaml`,
  ]) {
    try {
      sh(line);
    } catch (trouble) {
      console.warn(`the cluster was left part way: ${String(trouble)}`);
    }
  }
}

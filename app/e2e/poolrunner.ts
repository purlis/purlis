// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { execFileSync } from "node:child_process";
import process from "node:process";

/**
 * **A pool's runner, looked at from outside purlis** (Pool setup's specs): a command run inside it
 * and what of it is still there, asked of the engine or the cluster itself and never of the
 * window. What a chat wrote is read back here, so a chat that ran on this machine instead is seen,
 * and a pool removed is judged by what is left and not by its row.
 */
export interface Runner {
  /** Runs `script` with `sh` inside the pool's one runner, and answers what it printed. */
  sh(script: string): string;
  /** Everything of the pool's that is there now, each by its kind and name. */
  holds(): string[];
}

/** Longer than any one of these calls takes over the fixtures' slow links. */
const ONE_CALL_MS = 60_000;

/** What `argv` printed, or why it failed in its own words. */
export function ran(
  argv: readonly string[],
  input?: string,
  timeout: number = ONE_CALL_MS,
): string {
  const [program, ...args] = argv;
  return execFileSync(program, args, {
    encoding: "utf8",
    timeout,
    input,
    // Podman here is rootless, and finds its containers by this folder.
    env: {
      ...process.env,
      XDG_RUNTIME_DIR: process.env.XDG_RUNTIME_DIR ?? `/run/user/${process.getuid?.() ?? 0}`,
    },
  });
}

const lines = (printed: string) =>
  printed
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "");

/** This machine's Docker. */
export const DOCKER = ["docker"] as const;
/** Docker on the other machine of `tests/remote-docker/up.sh`, over SSH and over TLS. */
export const DOCKER_THERE = ["docker", "exec", "--interactive", "dind", "docker"] as const;
/** Podman on the other machine of `tests/remote-podman/up.sh`: this account's own. */
export const PODMAN_THERE = ["podman"] as const;

/** The label a runner's container carries, naming its pool (`dockerpool::LABEL`). */
const LABEL = "purlis.runner";

/** **The runner of pool `pool` on a container engine**, `engine` being how its client is run. */
export function onAnEngine(engine: readonly string[], pool: string): Runner {
  const containers = (...only: string[]) =>
    lines(
      ran([
        ...engine,
        "ps",
        ...only,
        "--no-trunc",
        "--filter",
        `label=${LABEL}=${pool}`,
        "--format",
        "{{.Names}}",
      ]),
    );
  return {
    sh(script) {
      const up = containers();
      if (up.length !== 1)
        throw new Error(`pool ${pool} has ${up.length} runners up (${up.join(", ")}), not one`);
      return ran([...engine, "exec", up[0], "sh", "-c", script]);
    },
    holds() {
      // A runner's container and its home volume are both named for the pool and this machine's
      // tag. The label misses no container, and the name none of its volumes.
      const volumes = lines(ran([...engine, "volume", "ls", "--format", "{{.Name}}"])).filter(
        (name) => name.startsWith(`purlis-runner-${pool}-`),
      );
      return [
        ...containers("--all").map((name) => `container ${name}`),
        ...volumes.map((name) => `volume ${name}`),
      ];
    },
  };
}

/** Where Kubernetes, kind, agent-sandbox and the operator run, none of them a pool's. */
const NOT_A_POOLS = [
  "agent-sandbox-system",
  "kube-node-lease",
  "kube-public",
  "kube-system",
  "local-path-storage",
  "purlis-system",
];

/**
 * **The runner of the one pool on the job's kind cluster**, by kubectl on the run's own kubeconfig:
 * its claim, what agent-sandbox makes of it, the pod and the volume claim, in any namespace.
 */
export function onTheCluster(): Runner {
  const objects = (kinds: string) =>
    lines(
      ran([
        "kubectl",
        "get",
        kinds,
        "--all-namespaces",
        "--no-headers",
        "--output",
        "custom-columns=KIND:.kind,NAMESPACE:.metadata.namespace,NAME:.metadata.name",
      ]),
    )
      .map((line) => line.split(/\s+/))
      .filter(([, namespace]) => !NOT_A_POOLS.includes(namespace));
  return {
    sh(script) {
      const pods = objects("pods");
      if (pods.length !== 1)
        throw new Error(
          `the cluster has ${pods.length} runners' pods, not one: ${pods.join("; ")}`,
        );
      const [[, namespace, pod]] = pods;
      return ran(["kubectl", "exec", "--namespace", namespace, pod, "--", "sh", "-c", script]);
    },
    holds() {
      return objects(
        "claims.runners.purlis.dev,sandboxclaims,sandboxes,pods,persistentvolumeclaims",
      ).map(([kind, namespace, name]) => `${kind} ${namespace}/${name}`);
    },
  };
}

/**
 * **The runner image `of` under a digest this machine's Docker doesn't hold**, so that a pool made
 * of it downloads it, and a download that can be held: `hold` stops the job's registry from
 * answering, and `letGo` lets it answer again. So a spec looks at a pool being made for as long as
 * it needs, however fast the machine is. Nothing but one label is added to the image.
 */
export function anImageToDownload(of: string): {
  image: string;
  hold: () => void;
  letGo: () => void;
} {
  const at = of.split("/")[0];
  // A try's own, so a retry finds none of the first try's here.
  const name = `${at}/pool-setup-held-${process.pid}`;
  const tag = `${name}:once`;
  ran(["docker", "build", "--quiet", "--tag", tag, "-"], `FROM ${of}\nLABEL held=${process.pid}\n`);
  ran(["docker", "push", "--quiet", tag]);
  const [image] = lines(
    ran([
      "docker",
      "image",
      "inspect",
      "--format",
      "{{range .RepoDigests}}{{println .}}{{end}}",
      tag,
    ]),
  ).filter((one) => one.startsWith(`${name}@`));
  ran(["docker", "image", "rm", tag]);
  const here = lines(ran(["docker", "image", "ls", "--format", "{{.Repository}}"]));
  if (here.includes(name))
    throw new Error(`${image} is still in this machine's Docker, so nothing would download it`);
  const registry = lines(
    ran(["docker", "ps", "--filter", `publish=${at.split(":")[1]}`, "--format", "{{.Names}}"]),
  );
  if (registry.length !== 1)
    throw new Error(`no one registry serves ${at} here: ${registry.join(", ") || "none"}`);
  let held = false;
  return {
    image,
    hold() {
      ran(["docker", "pause", registry[0]]);
      held = true;
    },
    letGo() {
      if (!held) return;
      ran(["docker", "unpause", registry[0]]);
      held = false;
    },
  };
}

// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { openUrl } from "@tauri-apps/plugin-opener";
import { useState } from "react";
import type { PoolSetupCheck } from "../bindings";
import { checkPoolNetwork } from "../pools";
import { Button } from "../ui/button/Button";
import { CheckLine, type CheckVerdict } from "../ui/checks/Checks";

/** What the answers mean, on GitHub: the docs site isn't published yet (ruling V38). */
export const ABOUT_NETWORK_POLICIES =
  "https://github.com/purlis/purlis/blob/main/docs/cluster-operator.md#whether-network-policies-are-enforced";

const verdictOf = (check: PoolSetupCheck): CheckVerdict =>
  check.verdict === "ok" || check.verdict === "warn" ? check.verdict : "skip";

/**
 * **Whether a cluster pool's cluster enforces network policies**, in the core's words: the same line
 * on Check the cluster, on the Pool step and on the pool's own row. It only informs, so a cluster
 * that doesn't is a warning with a link to what it means, and stops nothing. Check again has the
 * pool's runner try once more; before there is a pool, there is nothing to press.
 */
export function NetworkPoliciesLine({
  check,
  pool,
  onChecked,
}: {
  check: PoolSetupCheck;
  pool?: string | null;
  /** The answer may have moved: read again what is drawn. */
  onChecked?: () => void;
}) {
  const [checking, setChecking] = useState(false);
  const [refused, setRefused] = useState<string>();
  const again = (name: string) => {
    setChecking(true);
    setRefused(undefined);
    void checkPoolNetwork(name).then((why) => {
      setChecking(false);
      setRefused(why);
      onChecked?.();
    });
  };
  return (
    <CheckLine
      verdict={checking ? "running" : verdictOf(check)}
      title={check.title}
      trail={
        typeof pool === "string" && (
          <Button
            size="sm"
            pending={checking}
            pendingSays="Checking…"
            onPress={() => again(pool)}
          >
            Check again
          </Button>
        )
      }
    >
      {check.more}
      {check.verdict === "warn" && (
        <>
          {" "}
          <Button
            variant="link"
            className="said-link"
            onPress={() => void openUrl(ABOUT_NETWORK_POLICIES).catch(() => undefined)}
          >
            Read about network policies
          </Button>
        </>
      )}
      {refused !== undefined && <p role="alert">Couldn&apos;t check again: {refused}</p>}
    </CheckLine>
  );
}

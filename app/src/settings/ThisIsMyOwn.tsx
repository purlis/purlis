// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useId, useState } from "react";
import { markPoolOwned } from "../pools";
import { Switch } from "../ui/choice/Switch";

/** What marking a cluster pool as the person's own means (#4071): who else can read its runner. */
const MY_OWN_SAID =
  "Your cluster's admins, whoever holds the node or its storage, and anyone else allowed into this runner's pod can read what it holds, the vault values, tokens and logins purlis sends it among them. Turn this on only if you accept that. It stays off until you do, and purlis sends this runner nothing while it is off. Each vault value or token still asks you when it is sent. Your profiles, with their settings, go to it and sign in there while this is on. Either needs the cluster to vouch for the runner at that moment.";

/**
 * **This is my own** (#4071), a cluster pool's: off until the person turns it on, with who else can
 * read its runner said beside it. In the pool's Settings, and in Pool setup's Sign-ins step
 * (#10265), so setup never sends the person elsewhere for it.
 */
export function ThisIsMyOwn({ pool, owned }: { pool: string; owned: boolean }) {
  const said = useId();
  const [refused, setRefused] = useState<string | undefined>();
  return (
    <>
      <Switch
        isSelected={owned}
        aria-describedby={said}
        onChange={(to) => {
          void markPoolOwned(pool, to).then(setRefused);
        }}
      >
        This is my own
      </Switch>
      <p className="ui-setting-help ui-text-secondary" id={said}>
        {MY_OWN_SAID}
      </p>
      {refused !== undefined && (
        <p className="ui-setting-help ui-text-secondary" role="alert">
          {refused}
        </p>
      )}
    </>
  );
}

// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type ChatNetwork, type PlaneId, type ReachedBy } from "./bindings";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { RefusedRows } from "./settings/NetworkLists";
import { useSandboxCommands } from "./sandboxAsked";

/** What each reason a chat reaches a host is called, by the four words (#1662). */
const BY: Readonly<Record<ReachedBy, string>> = {
  open: "Open hosts",
  persona: "Persona hosts",
  allowed: "Allowed hosts",
};

/**
 * **A chat's Network view** (#1662, spec #1661): what chat `session` can reach now, by why it
 * reaches each host (Open hosts, Persona hosts, Allowed hosts), the sites only its browser
 * reaches, apart (#2364), and what its sandbox refused,
 * each with Allow where one may be kept. A chat started without the sandbox says it can reach
 * anything, and nothing more: purlis records nothing of it. Read once as the tab opens, and
 * again when a sandbox command of the window's returns.
 */
export function ChatNetworkTab({ plane, session }: { plane: PlaneId; session?: number }) {
  const [network, setNetwork] = useState<ChatNetwork>();
  const [said, setSaid] = useState<string>();
  const moved = useSandboxCommands();
  useEffect(() => {
    if (session === undefined) return;
    let gone = false;
    void commands
      .chatNetwork(plane, session)
      .then((done) => {
        if (gone) return;
        if (done.status === "error") setSaid(done.error);
        else {
          setSaid(undefined);
          setNetwork(done.data);
        }
      })
      .catch((err: unknown) => !gone && setSaid(String(err)));
    return () => {
      gone = true;
    };
  }, [plane, session, moved]);

  if (said !== undefined)
    return <EmptyState headline="purlis could not read this chat's network" body={said} />;
  if (session === undefined || (network !== undefined && !network.open))
    return (
      <EmptyState headline="This chat is not open" body="Open it again to see what it can reach." />
    );
  if (network === undefined)
    return <p className="chat-network">Reading this chat&apos;s network…</p>;
  // A run sent under the person's standing Allow had no Ask (#3409), so it is said here.
  const sent = network.standing_sends ?? [];
  const standing = sent.length > 0 && (
    <section aria-label="Sent under your standing Allow">
      <h2 className="ui-text-heading">Sent under your standing Allow</h2>
      <ul aria-label="Sent under your standing Allow">
        {sent.map((one, at) => (
          <li key={at} className="ui-text-body">
            <code className="ui-text-code">{one.tool}</code> on pool {one.pool},{" "}
            {new Date(one.at * 1000).toLocaleString()}
          </li>
        ))}
      </ul>
    </section>
  );
  if (!network.sandboxed)
    return (
      <div className="chat-network">
        <p>Not sandboxed: can reach anything.</p>
        {standing}
      </div>
    );
  const groups = (Object.keys(BY) as ReachedBy[])
    .map((by) => ({ by, hosts: network.reach.filter((one) => one.by === by) }))
    .filter((group) => group.hosts.length > 0);
  return (
    <div className="chat-network">
      <section aria-label="Can reach now">
        <h2>Can reach now</h2>
        {/* An administrator's managed Claude Code settings outrank purlis's (#1699): said,
            never changed, since the setting is theirs. The file named is theirs, as data. */}
        {network.local_ports != null && <p className="chat-network-local">{network.local_ports}</p>}
        {groups.length === 0 ? (
          <EmptyState
            variant="panel"
            headline="It can reach no host on the internet"
            body="A host you allow from a refusal below is listed here, under why it can reach it."
            testid="chat-network-reaches-none"
          />
        ) : (
          groups.map((group) => (
            <div key={group.by} className="sandbox-hosts">
              <span className="sandbox-what">{BY[group.by]}</span>
              <ul aria-label={BY[group.by]}>
                {group.hosts.map((one) => (
                  <li key={one.host}>
                    <code>{one.host}</code>
                  </li>
                ))}
              </ul>
            </div>
          ))
        )}
      </section>
      {/* **Apart from what the chat reaches** (#2364, spec #2008 story 74): a browser site is
          for its browser alone (ruled 2026-10-17), so it is never listed among the hosts above.
          Drawn only where there is one: a chat with no browser site says nothing of it. */}
      {network.browser_sites.length > 0 && (
        <section aria-label="Only its browser can reach">
          <h2 className="ui-text-heading">Only its browser can reach</h2>
          <p className="ui-text-secondary">
            You allowed these for its browser alone. Its commands reach one only where it is allowed
            for them as well.
          </p>
          <div className="sandbox-hosts">
            <span className="sandbox-what ui-text-label">Browser sites</span>
            <ul aria-label="Browser sites">
              {network.browser_sites.map((site) => (
                <li key={site} className="ui-text-body">
                  <code className="ui-text-code">{site}</code>
                </li>
              ))}
            </ul>
          </div>
        </section>
      )}
      {standing}
      <section aria-label="Blocked">
        <h2>Blocked</h2>
        {network.refused.length === 0 ? (
          <EmptyState
            variant="panel"
            headline="Nothing was blocked in the last 30 days"
            body="A connection its sandbox blocks is listed here, with Allow where it may be kept."
            testid="chat-network-refused-none"
          />
        ) : (
          <RefusedRows plane={plane} rows={network.refused} label="Blocked" />
        )}
      </section>
    </div>
  );
}

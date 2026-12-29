// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { whyOf } from "../commandAnswer";
import { useState } from "react";
import { commands, type PlaneId, type PoolSetupStep } from "../bindings";
import { ForgeDeviceSignIn } from "../ForgeDeviceSignIn";
import { ForgeGitLabSignIn } from "../ForgeGitLabSignIn";
import { forgeAccountsChanged } from "../ForgeSignInEnded";
import { ForgeTokenSignIn } from "../ForgeTokenSignIn";
import { type SettingsLink } from "../settings/links";
import { showSettingsLink } from "../settings/show";
import { Badge } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { Action, Say, StepHead } from "./parts";

/** Settings › You › Accounts, where the forge accounts are listed and signed out. */
const ACCOUNTS: SettingsLink = { group: "you.accounts" };

/** What gh and git push use in a chat on a pool (ADR 0128 D9, #8288), said as the core says it. */
const POOL_TODAY =
  "In a chat on a pool, gh and git push use your sign-in. Try it checks both on the pool's runner.";

/**
 * **Pool setup's Forge sign-in step** (#8244, ADR 0128): since One login the person's own sign-in
 * replaces an agent identity, and none is set up. The step says whether the person is signed in to
 * the forge their repos are on, as Settings › Accounts reads it (the core's `forge::accounts`),
 * and signs them in in place with the dialog Settings opens there: the browser's where the host has
 * an application for it, else a token's. It is done once they are signed in.
 *
 * What it says of a pool: a chat on a pool's runner paired with this machine uses the person's
 * sign-in for gh and git push (ADR 0128 D9, #8734), and Try it checks both there with a Probe
 * (#8288), saying itself where the runner is still on its token connection.
 *
 * The step keeps the id `identity`, so a setup saved with it skipped still loads. Nothing here
 * reads Agent identity's or GitLab access's items.
 */
export function IdentityStep({
  step,
  pool,
  plane,
  changed,
  onNext,
}: {
  step: PoolSetupStep;
  pool: string;
  plane: PlaneId;
  /** Read the setup again: the step moved. */
  changed: () => void;
  /** Go on to the next step. */
  onNext: () => void;
}) {
  const [trouble, setTrouble] = useState<string>();
  const [skipping, setSkipping] = useState(false);
  const [signingIn, setSigningIn] = useState<"browser" | "token">();

  const skip = (skipped: boolean) => {
    setSkipping(true);
    setTrouble(undefined);
    return commands
      .poolSetupSkip(pool, "identity", skipped)
      .then((said) => {
        if (said.status === "error") setTrouble(said.error);
        else changed();
      })
      .catch((why: unknown) => setTrouble(whyOf(why)))
      .finally(() => setSkipping(false));
  };
  const signedIn = () => {
    setSigningIn(undefined);
    forgeAccountsChanged();
    changed();
  };
  const skipButton = (
    <Button variant="ghost" pending={skipping} onPress={() => skip(true)}>
      Skip for now
    </Button>
  );
  const told = trouble && (
    <Say tone="trouble" title="That didn't work">
      {trouble}
    </Say>
  );

  if (step.state === "skipped")
    return (
      <>
        <StepHead title="Forge sign-in" />
        <Say tone="attention" title="You skipped this for now">
          You can sign in to your forge here, or in Settings › Accounts, at any time.
        </Say>
        {told}
        <Action main="Set it up now" pressing={skipping} onMain={() => skip(false)} />
      </>
    );

  if (step.state === "done")
    return (
      <>
        <StepHead
          title="Signed in"
          tag={<Badge variant="ok">Done</Badge>}
          lead={step.line ? `You're signed in as ${step.line}.` : "You're signed in."}
        />
        <p className="pool-setup-p">{POOL_TODAY}</p>
        <p className="pool-setup-does">To see your accounts or sign out, open them in Settings.</p>
        <Action main="Continue to Try it" onMain={onNext}>
          <Button variant="ghost" onPress={() => showSettingsLink(ACCOUNTS, plane)}>
            Open accounts
          </Button>
        </Action>
      </>
    );

  const forge = step.next?.id === "sign-in-to-forge" ? step.forge : null;
  return (
    <>
      <StepHead title={forge ? `Sign in to ${forge.host}` : "Forge sign-in"} lead={POOL_TODAY} />
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
      {told}
      <Action
        does={step.next?.does}
        main={step.next?.label}
        onMain={forge ? () => setSigningIn(forge.browser ? "browser" : "token") : changed}
      >
        {forge?.browser && (
          <Button variant="secondary" onPress={() => setSigningIn("token")}>
            Sign in with a token…
          </Button>
        )}
        {skipButton}
      </Action>
      {forge && signingIn === "browser" && forge.kind === "github" && (
        <ForgeDeviceSignIn
          host={forge.host}
          onCancel={() => setSigningIn(undefined)}
          onSignedIn={signedIn}
        />
      )}
      {forge && signingIn === "browser" && forge.kind === "gitlab" && (
        <ForgeGitLabSignIn
          host={forge.host}
          onCancel={() => setSigningIn(undefined)}
          onSignedIn={signedIn}
        />
      )}
      {forge && signingIn === "token" && (
        <ForgeTokenSignIn
          forge={forge.kind === "gitlab" ? "gitlab" : "github"}
          host={forge.host}
          onCancel={() => setSigningIn(undefined)}
          onSignedIn={signedIn}
        />
      )}
    </>
  );
}

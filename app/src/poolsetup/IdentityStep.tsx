// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PlaneId, type PoolSetupStep } from "../bindings";
import { ForgeDeviceSignIn } from "../ForgeDeviceSignIn";
import { ForgeGitLabSignIn } from "../ForgeGitLabSignIn";
import { forgeAccountsChanged } from "../ForgeSignInEnded";
import { ForgeTokenSignIn } from "../ForgeTokenSignIn";
import { askSettingsLink, type SettingsLink } from "../settings/links";
import { Badge } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { Action, Say, StepHead } from "./parts";

/** Settings › You › Accounts, where the forge accounts are listed and signed out. */
const ACCOUNTS: SettingsLink = { group: "you.accounts" };

/**
 * **Pool setup's Forge sign-in step** (#8244, ADR 0128): since One login, a chat on a pool works as
 * the person, through their own sign-in on the forge their repos are on, and no agent identity is
 * set up. The step says whether the person is signed in there, as Settings › Accounts reads it (the
 * core's `forge::accounts`), and signs them in in place with the dialogs Settings opens. It is done
 * once they are signed in, so Try it can start a chat on the pool that has gh and git push.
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
    void commands.poolSetupSkip(pool, "identity", skipped).then((said) => {
      setSkipping(false);
      if (said.status === "error") setTrouble(said.error);
      else changed();
    });
  };
  const signedIn = () => {
    setSigningIn(undefined);
    forgeAccountsChanged();
    changed();
  };
  const skipButton = (
    <Button variant="ghost" isDisabled={skipping} onPress={() => skip(true)}>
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
          In chats on {pool}, gh and git push can't reach your forge until you sign in.
        </Say>
        {told}
        <Action main="Set it up now" busy={skipping} onMain={() => skip(false)} />
      </>
    );

  if (step.state === "done")
    return (
      <>
        <StepHead
          title="Signed in"
          tag={<Badge variant="ok">Done</Badge>}
          lead={`Chats on ${pool} use your sign-in${step.line ? `, ${step.line},` : ""} for gh and git push.`}
        />
        <p className="pool-setup-does">To see your accounts or sign out, open them in Settings.</p>
        <Action main="Continue to Try it" onMain={onNext}>
          <Button variant="ghost" onPress={() => askSettingsLink(plane, ACCOUNTS)}>
            Open accounts
          </Button>
        </Action>
      </>
    );

  const forge = step.next?.id === "sign-in-to-forge" ? step.forge : null;
  return (
    <>
      <StepHead
        title={forge ? `Sign in to ${forge.host}` : "Forge sign-in"}
        lead="Chats on the pool use your own sign-in for gh and git push. Its token stays on this machine."
      />
      {step.findings.map((finding) => (
        <p key={finding} className="pool-setup-p">
          {finding}
        </p>
      ))}
      {told}
      <Action
        does={step.next?.does}
        main={step.next?.label}
        onMain={forge ? () => setSigningIn("browser") : changed}
      >
        {forge && (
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

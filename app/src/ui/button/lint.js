// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The button family's lint** (`eslint.ui-rules.js` finds this file, #3387):
 *
 * `purlis/button-family` (error: the button family has moved): a raw `<button>` is an error,
 * whatever its role or class, since every family has moved and none lets one through any more
 * (#2930); and no control outside `src/ui` wears the
 * family's old classes (`ui-button`, `ui-button-primary`, `ui-button-row`, …), whose look the
 * family draws from its wrapper's attributes. A screen gives a `Button` a place (`className`
 * for margin, width, order), never a look.
 *
 * `purlis/button-at-work` (error, #10789): a `Button` or an `IconButton` says it works by its
 * `pending`, and one beside it by its `unavailable`; never `aria-busy` or `aria-disabled` by hand,
 * nor an `isDisabled` that names a busy flag, which drops the keyboard to the page (#9835). A
 * press reaches the core through helpers and parents no rule here can follow, so this holds how a
 * button says it works, and not that every one does: a handler that returns its promise does.
 * **It is off in the files still to move** ({@link off}), a list that only shrinks.
 */

import { attributeOf, classStrings } from "../familyLint.js";

/** The button family's old styling classes: `ui-button` and every `ui-button-*`. */
const BUTTON_CLASS = /(?:^|\s)ui-button(?:-[\w-]+)?(?=\s|$)/;

const buttonFamily = {
  meta: {
    type: "problem",
    docs: { description: "A button is the shared Button family, never a hand-drawn control" },
    messages: {
      oldClass:
        "`{{word}}` is the button family's old class: draw it as `<Button>`, `<IconButton>`, `<ToggleButton>` or `<ButtonRow>` from `ui/button/Button` with a `variant` and a `size` (docs/ui-primitives.md).",
      raw: "A raw `<button>` is the button family's `<Button>`, `<IconButton>` or `<ToggleButton>` (`ui/button/Button`), or the control of the family it belongs to (a tab's `TabCloser`, a list's row, a menu's item).",
    },
    schema: [],
  },
  create(context) {
    return {
      JSXAttribute(node) {
        if (node.name.name !== "className") return;
        for (const [at, text] of classStrings(node.value)) {
          const found = BUTTON_CLASS.exec(text);
          if (found)
            context.report({ node: at, messageId: "oldClass", data: { word: found[0].trim() } });
        }
      },
      JSXOpeningElement(node) {
        if (node.name.type !== "JSXIdentifier" || node.name.name !== "button") return;
        context.report({ node, messageId: "raw" });
      },
    };
  },
};

/** The names a busy flag goes by in the window, as `busyMains.guard.test.ts` lists them. */
const BUSY =
  /^(?:busy|pending|loading|checking|saving|running|sending|deleting|making|removing|working|adding|creating|marking|writing|renaming|pinning|unpinning|stopping|starting|signing|answering|publishing|opening|closing|copying|moving|updating|applying|submitting|fetching|comparing|pairing|regenerating)$/;

/** The first busy flag `node`'s expression names, a member's name (`now.busy`) included. What a
 *  function in it does is no part of what it is. */
function busyFlagIn(node) {
  if (!node || typeof node.type !== "string" || /Function/.test(node.type)) return undefined;
  if (node.type === "Identifier") return BUSY.test(node.name) ? node.name : undefined;
  for (const [key, value] of Object.entries(node)) {
    if (key === "parent") continue;
    for (const child of [value].flat()) {
      const found = child && typeof child === "object" ? busyFlagIn(child) : undefined;
      if (found !== undefined) return found;
    }
  }
  return undefined;
}

const buttonAtWork = {
  meta: {
    type: "problem",
    docs: { description: "A button says it works by `pending`, never by hand" },
    messages: {
      byHand:
        "`{{name}}` by hand: the button whose press is at work is `pending`, and one off beside it is `unavailable` (docs/ui-primitives.md).",
      disabled:
        "`isDisabled` by the busy flag `{{name}}` drops the keyboard's focus: the button whose press is at work is `pending`, and one off beside it is `unavailable` (docs/ui-primitives.md).",
    },
    schema: [],
  },
  create(context) {
    return {
      JSXOpeningElement(node) {
        if (node.name.type !== "JSXIdentifier" || !/^(?:Icon)?Button$/.test(node.name.name)) return;
        for (const name of ["aria-busy", "aria-disabled"]) {
          const at = attributeOf(node, name);
          if (at) context.report({ node: at, messageId: "byHand", data: { name } });
        }
        const disabled = attributeOf(node, "isDisabled");
        const name = busyFlagIn(disabled?.value);
        if (name !== undefined)
          context.report({ node: disabled, messageId: "disabled", data: { name } });
      },
    };
  },
};

/** This folder's rules, by name: `purlis/<name>` in `eslint.config.js`, an error. */
export const rules = {
  "button-family": buttonFamily,
  "button-at-work": buttonAtWork,
};

/**
 * **The files `button-at-work` is still off in** (#10789): each writes by hand how a button works
 * and is to move. **Only shrinks**: `lint.test.ts` fails on one that has nothing left to move.
 */
export const off = {
  "button-at-work": [
    "src/AgentIdentityTab.tsx",
    "src/AnswerQuestion.tsx",
    "src/ArtifactRegenerate.tsx",
    "src/ArtifactTab.tsx",
    "src/BlockWaysOut.tsx",
    "src/BrowserProof.tsx",
    "src/BrowserTimeline.tsx",
    "src/BrowserView.tsx",
    "src/CreateOnForge.tsx",
    "src/DevicesView.tsx",
    "src/Doctor.tsx",
    "src/FinishedTasks.tsx",
    "src/FirstRun.tsx",
    "src/FirstTaskTab.tsx",
    "src/GitIdentityForm.tsx",
    "src/GitLabAccessTab.tsx",
    "src/GitMissing.tsx",
    "src/ImportCliLogin.tsx",
    "src/MakeItAProject.tsx",
    "src/MemoryTab.tsx",
    "src/Notice.tsx",
    "src/PanelList.tsx",
    "src/PassOnNotice.tsx",
    "src/PersonaProfileMissing.tsx",
    "src/ProposedChangeTab.tsx",
    "src/QuizClosing.tsx",
    "src/RaiseLimit.tsx",
    "src/RepoInstructionsTab.tsx",
    "src/ReportDraftNotices.tsx",
    "src/RunnerWriteTab.tsx",
    "src/SandboxBlockNotice.tsx",
    "src/SandboxChoose.tsx",
    "src/SavingUpdate.tsx",
    "src/SavingView.tsx",
    "src/SecretAskNotice.tsx",
    "src/SkillDetails.tsx",
    "src/SkillEditor.tsx",
    "src/SkillGrades.tsx",
    "src/SkillLibrarySelect.tsx",
    "src/SkillPage.tsx",
    "src/SkillPins.tsx",
    "src/SkillSetReview.tsx",
    "src/SkillSources.tsx",
    "src/SkillStudioDeleted.tsx",
    "src/SkillStudioDrafts.tsx",
    "src/SkillStudioRouting.tsx",
    "src/SkillStudioTab.tsx",
    "src/SkillsList.tsx",
    "src/StartChat.tsx",
    "src/TaskBlocksNotice.tsx",
    "src/TaskEnd.tsx",
    "src/Updates.tsx",
    "src/VaultSignIn.tsx",
    "src/VaultTab.tsx",
    "src/VaultVariables.tsx",
    "src/WorkItemPane.tsx",
    "src/WorkspaceRepos.tsx",
    "src/personaSkills.tsx",
    "src/phone/ChatActs.tsx",
    "src/phone/Conversation.tsx",
    "src/phone/NewChat.tsx",
    "src/phone/ScreenPage.tsx",
    "src/phone/Settings.tsx",
    "src/poolsetup/ClusterSteps.tsx",
    "src/poolsetup/ConnectStep.tsx",
    "src/poolsetup/GetHelp.tsx",
    "src/poolsetup/SignInsStep.tsx",
    "src/poolsetup/WhoCanSignIn.tsx",
    "src/poolsetup/parts.tsx",
    "src/settings/Collection.tsx",
    "src/settings/DispatchGrants.tsx",
    "src/settings/HostForge.tsx",
    "src/settings/HostsTable.tsx",
    "src/settings/NetworkLists.tsx",
    "src/settings/PoolKept.tsx",
    "src/settings/PoolProfiles.tsx",
    "src/settings/RawToml.tsx",
    "src/settings/SettingsTab.tsx",
    "src/settings/discover.tsx",
    "src/settings/policy.tsx",
    "src/settings/pools.tsx",
    "src/settings/profiles.tsx",
    "src/settings/signing.tsx",
    "src/settings/teamPolicy.tsx",
    "src/settings/yourLevel.tsx",
  ],
};

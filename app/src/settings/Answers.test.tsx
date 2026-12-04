// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { Answers, AnswersView, deviceSaid, stateSaid } from "./Answers";
import { AnswersNotices } from "../AnswersNotices";
import { SETTINGS_LINK, type SettingsLinkAsk } from "./links";
import {
  DENIED,
  HOLDS,
  IMPORTED,
  IMPORT_FAILED,
  OWNER_RECORDS_LOST,
  ROOT_GIT_ABOVE,
  ROOT_GIT_NOT_A_FOLDER,
  ROOT_GIT_SETTLING,
  ROOT_GIT_UNHELD,
  ROOT_GIT_UNRECORDED,
  WAITING_FOR_CONFIRM,
} from "./answersFixture";

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/op/project";
const IDS = { id: "sealed-answers", labelledBy: undefined };

describe("the device id in Settings", () => {
  it("the_person_confirming_the_id_in_the_window_names_the_id_it_showed", async () => {
    const sent: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "answers_shown") return WAITING_FOR_CONFIRM;
      if (cmd === "confirm_device_id") {
        sent.push(args);
        return { state: "confirmed", id: WAITING_FOR_CONFIRM.device.id };
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<Answers plane={PLANE} ids={IDS} />);
    const confirm = await screen.findByRole("button", { name: "Confirm device id" });
    expect(screen.getByText(/isn't confirmed yet/)).toBeTruthy();
    fireEvent.click(confirm);
    await waitFor(() => expect(screen.getByText(/Rules can name it/)).toBeTruthy());
    expect(sent).toEqual([{ plane: PLANE, id: WAITING_FOR_CONFIRM.device.id }]);
    expect(screen.queryByRole("button", { name: "Confirm device id" })).toBeNull();
  });

  it("the_id_is_a_label_with_no_rename", () => {
    render(<AnswersView shown={WAITING_FOR_CONFIRM} busy={false} onConfirm={() => {}} ids={IDS} />);
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("button", { name: /rename/i })).toBeNull();
    expect(screen.getByText(/01JABCDEFGHJKMNPQRSTVWXYZ0/)).toBeTruthy();
  });

  it("an_unset_id_has_nothing_to_confirm_and_says_why", () => {
    render(<AnswersView shown={DENIED} busy={false} onConfirm={() => {}} ids={IDS} />);
    expect(screen.queryByRole("button", { name: "Confirm device id" })).toBeNull();
    expect(screen.getByText(/no device id yet/)).toBeTruthy();
  });

  it("a_refusal_of_the_confirm_is_said", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return WAITING_FOR_CONFIRM;
      if (cmd === "confirm_device_id") throw "the device id is not the one that was shown";
      throw new Error(`unexpected ${cmd}`);
    });
    render(<Answers plane={PLANE} ids={IDS} />);
    fireEvent.click(await screen.findByRole("button", { name: "Confirm device id" }));
    await screen.findByText(/not the one that was shown/);
    expect(screen.getByRole("button", { name: "Confirm device id" })).toBeTruthy();
  });

  it("says_each_state_in_its_own_words", () => {
    const said = [
      HOLDS,
      DENIED,
      { ...HOLDS, state: "no-keyring" },
      { ...HOLDS, state: "fresh" },
    ].map(stateSaid);
    expect(new Set(said).size).toBe(4);
    expect(deviceSaid(HOLDS)).toContain("Rules can name it");
  });
});

describe("the sealed answers' Notices", () => {
  it("imported_nevers_are_listed_in_a_notice_that_can_be_dismissed", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return IMPORTED;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause^="answers-imported"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("steward -> devops, qa -> prod");
    // The files they came from are still read (the dispatch check, this machine's confirmed
    // hosts): the Notice never calls them safe to delete.
    expect(notice).not.toHaveTextContent("delete");
    fireEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() =>
      expect(document.querySelector('[data-cause^="answers-imported"]')).toBeNull(),
    );
  });

  it("a_deny_state_is_a_notice_that_links_to_the_sealed_answers", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return DENIED;
      throw new Error(`unexpected ${cmd}`);
    });
    const links: SettingsLinkAsk[] = [];
    const hear = (event: Event) => links.push((event as CustomEvent<SettingsLinkAsk>).detail);
    window.addEventListener(SETTINGS_LINK, hear);
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause^="answers-deny"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("nothing they allow holds");
    expect(notice).toHaveTextContent("anchored at /old/place");
    fireEvent.click(screen.getByRole("button", { name: "Show sealed answers" }));
    window.removeEventListener(SETTINGS_LINK, hear);
    expect(links[0]?.link).toEqual({
      group: "project.sandbox",
      setting: "project.sandbox.sealedAnswers",
    });
  });

  it("an_import_that_failed_says_so_beside_the_deny_state", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return IMPORT_FAILED;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-import-failed"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-cause^="answers-deny"]')).not.toBeNull();
  });

  it("a_lost_owner_record_is_a_notice_that_links_to_the_sealed_answers", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return OWNER_RECORDS_LOST;
      throw new Error(`unexpected ${cmd}`);
    });
    const links: SettingsLinkAsk[] = [];
    const hear = (event: Event) => links.push((event as CustomEvent<SettingsLinkAsk>).detail);
    window.addEventListener(SETTINGS_LINK, hear);
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-owner-records-lost"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("missing or was changed");
    expect(notice).toHaveTextContent("records no new owner");
    fireEvent.click(screen.getByRole("button", { name: "Show sealed answers" }));
    window.removeEventListener(SETTINGS_LINK, hear);
    expect(links[0]?.link).toEqual({
      group: "project.sandbox",
      setting: "project.sandbox.sealedAnswers",
    });
    fireEvent.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-owner-records-lost"]')).toBeNull(),
    );
  });

  it("the_lost_owner_records_notice_says_what_to_press_and_forgetting_them_clears_it", async () => {
    const sent: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "answers_shown") return OWNER_RECORDS_LOST;
      if (cmd === "forget_lost_owner_records") {
        sent.push(args);
        return HOLDS;
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-owner-records-lost"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("Press Forget the lost owner records");
    expect(notice).toHaveTextContent("the next chat to claim one owns it");
    fireEvent.click(screen.getByRole("button", { name: "Forget the lost owner records" }));
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-owner-records-lost"]')).toBeNull(),
    );
    expect(sent).toEqual([{ plane: PLANE }]);
  });

  it("a_forget_that_fails_says_why_and_keeps_the_notice", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return OWNER_RECORDS_LOST;
      if (cmd === "forget_lost_owner_records") {
        throw "purlis could not forget the lost owner records, so nothing changed: the plane's answers are in the deny state";
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-owner-records-lost"]')).not.toBeNull(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Forget the lost owner records" }));
    const failed = await waitFor(() => {
      const found = document.querySelector('[data-cause^="answers-owner-records-not-forgotten"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(failed).toHaveTextContent("could not forget the lost owner records");
    expect(document.querySelector('[data-cause="answers-owner-records-lost"]')).not.toBeNull();
  });

  it("a_repository_not_recorded_says_the_project_is_strict_and_recording_it_clears_it", async () => {
    const sent: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "answers_shown") return ROOT_GIT_UNRECORDED;
      if (cmd === "record_root_git") {
        sent.push(args);
        return HOLDS;
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-root-git-unrecorded"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("the project runs as strict");
    expect(notice).toHaveTextContent("press Record this repository");
    expect(notice).toHaveTextContent("A chat may have made it");
    fireEvent.click(screen.getByRole("button", { name: "Record this repository" }));
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).toBeNull(),
    );
    expect(sent).toEqual([{ plane: PLANE }]);
  });

  it("a_record_that_fails_says_why_and_keeps_the_notice", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return ROOT_GIT_UNRECORDED;
      if (cmd === "record_root_git") {
        throw "purlis could not record the project's .git, so nothing changed: the folder is read-only";
      }
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).not.toBeNull(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Record this repository" }));
    const failed = await waitFor(() => {
      const found = document.querySelector('[data-cause^="answers-root-git-not-recorded"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(failed).toHaveTextContent("could not record the project's .git");
    expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).not.toBeNull();
  });

  it("a_recorded_repository_says_the_project_is_strict_until_purlis_checks_it_again", async () => {
    // #8892: a record left settling (an app that quit before it looked again) says why the
    // project is still strict, with no press that would record it again.
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return ROOT_GIT_UNRECORDED;
      if (cmd === "record_root_git") return ROOT_GIT_SETTLING;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    await waitFor(() =>
      expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).not.toBeNull(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Record this repository" }));
    const settling = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-root-git-settling"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(settling).toHaveTextContent("has not yet checked it again");
    expect(settling).toHaveTextContent("the project runs as strict");
    expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).toBeNull();
    expect(screen.queryByRole("button", { name: "Record this repository" })).toBeNull();
  });

  it("a_repository_chats_can_still_write_offers_restart_chats_before_record", async () => {
    // #8892: while a chat kept running from before this window opened runs on, Record is not
    // offered: Restart chats is, and it restarts exactly those chats. The one limit purlis
    // does not look for, a program a chat left running, is said with what to do.
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return ROOT_GIT_UNHELD;
      throw new Error(`unexpected ${cmd}`);
    });
    const restarted: number[][] = [];
    render(
      <AnswersNotices plane={PLANE} restartThem={(sessions) => restarted.push([...sessions])} />,
    );
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-root-git-unrecorded"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("kept running from before this window opened");
    expect(notice).toHaveTextContent(
      "If a chat may have left a program running, end that program yourself, or log out or restart the computer, first: restarting purlis does not end it.",
    );
    expect(notice).toHaveTextContent("What it holds when you press is what purlis trusts");
    expect(screen.queryByRole("button", { name: "Record this repository" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Restart chats" }));
    expect(restarted).toEqual([[3, 5]]);
  });

  it("a_repository_above_the_project_not_recorded_says_so_with_a_way_out", async () => {
    // #8892: a nested project under a repository purlis did not record, or with a .git between,
    // is strict, and recording its own folder would not change that.
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return ROOT_GIT_ABOVE;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-root-git-above"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("Recording this folder does not change that");
    expect(notice).toHaveTextContent("remove the .git between");
    expect(screen.queryByRole("button", { name: "Record this repository" })).toBeNull();
    expect(screen.getByRole("button", { name: "Show sealed answers" })).toBeTruthy();
  });

  it("a_root_git_that_is_a_file_or_a_link_is_said_with_no_record_press", async () => {
    // #8892: Record this repository refuses a .git that is a file or a link, so the Notice says
    // why and offers no press that always fails.
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return ROOT_GIT_NOT_A_FOLDER;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    const notice = await waitFor(() => {
      const found = document.querySelector('[data-cause="answers-root-git-not-a-folder"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("is a file or a link");
    expect(notice).toHaveTextContent("purlis records only a .git folder");
    expect(document.querySelector('[data-cause="answers-root-git-unrecorded"]')).toBeNull();
    expect(screen.queryByRole("button", { name: "Record this repository" })).toBeNull();
    expect(screen.getByRole("button", { name: "Show sealed answers" })).toBeTruthy();
  });

  it("answers_that_hold_say_nothing", async () => {
    mockIPC((cmd) => {
      if (cmd === "answers_shown") return HOLDS;
      throw new Error(`unexpected ${cmd}`);
    });
    render(<AnswersNotices plane={PLANE} />);
    await waitFor(() => expect(document.body).toBeTruthy());
    expect(document.querySelector("[data-cause]")).toBeNull();
  });
});

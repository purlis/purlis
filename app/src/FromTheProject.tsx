// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { memo } from "react";
import type { PlaneId } from "./bindings";
import { ProjectHostsNotice } from "./ProjectHostsNotice";
import { ProjectPresetsNotice } from "./ProjectPresetsNotice";
import { ProjectDispatchNotice } from "./ProjectDispatchNotice";
import type { SettingsLink } from "./settings/links";

/**
 * **What teammates changed in the project** (#5646, ADR 0119): its hosts and browser sites, its
 * Internet access presets and its dispatch grants. Listed under Updates' Project, never among the
 * Notices and never counted: each is told once, and asks the person nothing that blocks a chat of
 * theirs. purlis has no Notice of the purlis version a project expects yet.
 *
 * Each Notice reads what it says from its own store, so this takes the project and where Review
 * opens alone (FS-W3, #7911), and the Updates it is drawn in is not drawn again for a draw of the
 * window that moved neither.
 */
export const FromTheProject = memo(function FromTheProject({
  plane,
  openSettingsAt,
}: {
  plane: PlaneId;
  /** Opens the settings at `link`: Review on each of them. */
  openSettingsAt: (link: SettingsLink) => void;
}) {
  return (
    <>
      {/* **The project's own hosts changed** (#1341): told once to each teammate. With them,
          the project's browser sites (#2443), each told before it reaches their browsers. */}
      <ProjectHostsNotice
        plane={plane}
        onReview={() => openSettingsAt({ group: "project.sandbox" })}
      />
      {/* **The project's Internet access presets changed** (#1385): told once to each
          teammate, so a preset that widens never widens unseen. */}
      <ProjectPresetsNotice
        plane={plane}
        onReview={() => openSettingsAt({ group: "project.sandbox" })}
      />
      {/* **A teammate's dispatch grant arrived** (#1506): said here, at the window's level,
          when the project's settings gain one this person has not answered. */}
      <ProjectDispatchNotice
        plane={plane}
        onReview={() => openSettingsAt({ group: "project.dispatch" })}
      />
    </>
  );
});

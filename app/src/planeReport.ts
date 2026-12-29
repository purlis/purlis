// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { type PlaneSaving, type ProjectRetried } from "./bindings";
import { type Offer, type Ran, type Said } from "./actions";
import { type Place } from "./pieceViews";
import { type Asking } from "./NeedsYou";
import { type QuietChat } from "./chatState";
import { type Ending } from "./QuitWarning";
import { type SandboxSaid } from "./SandboxMark";
import { type StandingNotice } from "./ChipNotices";
import { type FleetChat } from "./everyChat";
import { type Lent } from "./AllChats";

/**
 * **What a project and the window tell each other** (#1035, split out of `PlaneView.tsx`): what
 * a project reports about itself (`PlaneReport`), what it asks the window to do
 * (`WindowDoing`), and a first chat asked for in a repository opened into it (`FirstChat`).
 */

/** A first chat asked for in a repository opened into a project (FR-4). */
export type FirstChat = {
  /** The workspace named after the repository. */
  workspace: string;
  /** The repo's clone in it, where the chat starts. */
  cwd: string;
  /** The one harness signed in on this machine, which the chat starts on without the picker;
   *  `null` when there is a choice to make. */
  harness: string | null;
  /** Whether no harness is installed on this machine: the first chat is then the harness
   *  setup tab instead of the picker (FR-29). */
  noneInstalled: boolean;
  /** How many of the repo's agent instruction files can go into the workspace's memory
   *  (FR-18a): offered in a tab beside the chat when there are any. */
  instructions: number;
  /** Which ask this is, so each is answered once. */
  at: number;
};

/** What this project told the window about itself. */
export type PlaneReport = {
  /** Every chat it has open, with what each one is doing — what a quit would end. */
  ending: Ending[];
  /** How many of its tasks wait on their requests (#10654): most have no tab, so {@link ending}
   *  does not list them, and closing the project ends them too. */
  waitingOnRequests?: number;
  /** Everything this project can do, for the window's one palette to list. */
  offers: Offer[];
  /** How the window carries a row out: this project's own dispatcher, so a row the palette
   *  runs reaches this project's live arrangement and no other's. */
  run: (offer: Offer) => Promise<Ran>;
  /** What its last action answered, drawn by the window beside the palette. */
  said?: Said;
  /** Its chats asking for the operator: for its own tab to count, and for the title bar's
   *  list (charter-app#249). */
  asking: Asking[];
  /** Its chats that can be waiting without saying so (charter-app#52): the title bar's faint
   *  hand, and the Notices each Inbox lists for them (#1695). */
  quiet: readonly QuietChat[];
  /** Whether the core has answered what it already had open. Until it has, "no tabs" is
   *  "not yet", and a quit that read it as "nothing is running" would end the lot. */
  settled: boolean;
  /** Whether its plane has been read at all: until it has, which workspace it is on is not
   *  known, and the window waits before drawing that workspace's theme. */
  read: boolean;
  /** The workspace it is on by its name, `undefined` outside every workspace: whose
   *  `workspace.json` is a layer of the theme the window draws (charter-app#281). */
  workspace?: string;
  /** That workspace's colour, a palette name or `#rrggbb`, or `null`: what the window's accent
   *  and focus ring are tinted with while it is in front (charter-app#281). */
  colour?: string | null;
  /** How much the sandbox of the chat in front holds (#2071), as its tab says it: what the
   *  title bar shows while this project is in front. `null` where no chat is in front. */
  sandbox?: SandboxSaid | null;
  /** Whether a Work view is drawn in its tab in front (W6, #737): what the window tells the
   *  forge poller while this project is in front (`mergeFocus.ts`). */
  workView?: boolean;
  /** Where this project's unsaved work sits (charter-app#302), once read. */
  saving?: PlaneSaving;
  /** Whether a read of {@link saving} has answered, however it answered (#5325). */
  savingRead: boolean;
  /** Why this purlis opens it read-only, or undefined (#826): the title bar's save is off with
   *  it while the project is in front. */
  readOnly?: string;
  /** The branch the explorer has picked in the workspace in front, or none: the narrowest
   *  scope ⌘P finds files in (FM-7). */
  branch?: Place;
  /** Its workspaces, once its plane is read: the title bar's chips and switchers (#2916). */
  workspaces?: ReportedWorkspaces;
  /** **Its chats, as All chats lists them** (#6013): told again only when one of them changes
   *  state, name or place, never for a chat that only moved. */
  fleet?: readonly FleetChat[];
  /** Its own chats' stores, which All chats' rows in this window read live from (#6013). */
  lent?: Lent;
};

/**
 * **A project's workspaces, as the title bar draws them** (#2916): every one but the plane root,
 * in the order the palette lists them (the pins first, in the order they were pinned), its pins,
 * the one in front (the root's own name, `actions.OUTSIDE`, when it is the root), and how many
 * things wait on the person in each, the root's under its name too.
 */
export type ReportedWorkspaces = {
  names: readonly string[];
  pins: readonly string[];
  /** **Pins whose workspace is gone, kept dormant** (V91c as amended, NO-1), in the store's
   *  order: drawn as dormant chips after the pins, which a notice about them hangs from (#3651). */
  dormant?: readonly string[];
  /** Forgets a dormant pin for good, with an Undo for this run in the Notices centre ("Forgot
   *  the pin to X"): the dormant notice's Forget, wherever it is drawn. */
  forget?: (workspace: string) => void;
  /** Puts the pins in `order` (#3128): a chip's drag along the title bar. */
  arrange?: (order: readonly string[]) => void;
  /** **What stands about its workspaces**, one line each (#3650): its low disks (#10747) and its
   *  stale repos, read by the project and listed in its Inbox, hung from each one's chip too,
   *  with the same ways. */
  standing?: readonly StandingNotice[];
  focused?: string;
  waiting: Readonly<Record<string, number>>;
  /** **How many chats are working in each workspace** (#3127), by name, the root's under its own
   *  (`actions.OUTSIDE`); a workspace with none is not here. Its chip's working mark. */
  working?: Readonly<Record<string, number>>;
};

/** What a project asks the WINDOW to do, because the window is what holds projects. */
export type WindowDoing = {
  openProject: () => void;
  /** Retry on a project (#5324): the window's, whose row says how its load is going, and the one
   *  action behind that row and a waiting task's row in the project's sidebar. */
  retryProject: (plane: string) => Promise<ProjectRetried | undefined>;
  /** Shows the dialog that makes a new project. The window's, like the opener: what it ends in
   *  is another project tab, and the open it ends in is the gated one (ADR 0035). */
  createProject: () => void;
  /** Shows what has contributed what to this window. The window's and not a project's: an
   *  extension is machine state (ADR 0041), so it is the same list behind every tab. */
  showExtensions: () => void;
  /** Focus mode on or off (#2921, N32): the window's, whose rail, bars and panels it hides. */
  toggleFocusMode: () => void;
  /** Puts the app's `charter` on a terminal's PATH. The window's: it is about the machine. */
  installCli: () => Promise<Ran>;
  selectProject: (plane: string) => void;
  /** Opens the project switcher (FR-27). The window's: the palette and the projects are. */
  switchProject: () => void;
  closeProject: (plane: string) => Promise<Ran>;
  /** Moves a project into another window, or a new one (charter#126). The window's, because
   *  the window is what holds projects. */
  moveProject: (plane: string, to: string | null) => Promise<Ran>;
  /** Brings a project to the front and opens Settings at its Project level (SE-19). The
   *  window's, because the project may not be the one in front, and only the window can bring
   *  it there. */
  openSettings: (plane: string) => void;
  /** Brings a project to the front and opens its Saving tab (charter-app#294). */
  openSaving: (plane: string) => void;
  openPoolSetup: (plane: string) => void;
  /** Shows Settings over the window (SE-16) at the focused level of the project in front
   *  (SE-23), or at You over the Welcome when there is none. The window's, because which
   *  project is in front is. */
  showSettingsAtFocus: () => void;
  /** Shows Settings over the window at the You level (SE-23): over the project in front, or
   *  over the Welcome when there is none. */
  openYourSettings: () => void;
  /** Pinning a PROJECT is the window's, because the project strip is: a project that is not
   *  in front draws nothing, and its pin still has to be on that strip (ADR 0039). */
  pinProject: (plane: string, pinned: boolean) => Promise<Ran>;
  quit: () => void;
};

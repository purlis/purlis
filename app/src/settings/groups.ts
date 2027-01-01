// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";
import type { SettingsEdit, SettingsStep, SettingsWhich } from "../bindings";
import type { Entry, Shown } from "./fileControls";
import type { Badge, Option, Reset, RowIds } from "./components";

/**
 * **Settings groups are data** (V89b, the spec on #558): each group is declared once, with a
 * stable id, a label, a line of help and its settings, and Settings draws whatever it is
 * handed. The group's half of that shape is what every level shares.
 *
 * **A setting is one of two shapes** ({@link Setting}). A value kept in a settings file is
 * *declared* ({@link FileSetting}): the key it is at, how its control is drawn, how it reads its
 * value out of the file and the edits a new value makes — Project settings' `Control`
 * (`fileControls.ts`) with the file it is kept in. One tab-level driver then writes it, undoes it
 * and says why a write was refused (`project.ts`), and SE-2's registry can supply the same
 * shape. A value kept in a store of its own — all the You level has — is *live*
 * ({@link LiveSetting}): a hook that draws its control, the escape hatch.
 *
 * **The id is the group's address** (V89c): `you.text`, `project.saving`. A link that says
 * "change X in Settings" names it, so it never changes once shipped; a label can.
 */
export type SettingsGroup = {
  /** The stable address: `<level>.<group>`. */
  id: string;
  label: string;
  /** One line on what the group is for, said under its heading. */
  help: string;
  /** Other words the filter finds the group by, never drawn (#5688), as the catalogue's. */
  also?: readonly string[];
  settings: readonly Setting[];
  /** Sentences about what is in force in this group, the core's: drawn under its help. */
  notes?: readonly string[];
  /** Rows drawn after the group's collection: what the group explains rather than sets, such as
   *  the Sandbox page's "What chats can change" (#1340). */
  after?: readonly LiveSetting[];
  /** The collection the group holds, when it holds one (ST-3): its entries, each with Remove,
   *  and an Add form. A group with a collection is offered even while it has no entry. */
  collection?: Collection;
  /** A page of the group before it in the nav (ST-4, V91e): one entry of that group's
   *  collection with many fields — a harness profile — drawn indented under it. */
  sub?: boolean;
  /** Links out of Settings, to where what the group is about has its home (#1387): drawn under
   *  its help and notes. A group with a link is offered even while it has no setting, since
   *  the link is the way to one. */
  links?: readonly GroupLink[];
  /** What the group says while it has no setting (#1198): why, in a sentence. */
  empty?: string;
  /** Where the group's values are kept, for a group whose rows say it of themselves nowhere —
   *  Dispatch's tables (DS-10, after DS-8's once per group): said once, at the end of its help.
   *  A group of file settings says its home's instead. */
  kept?: string;
};

/**
 * **A link out of Settings** (#1387, #1388): its words, and the row of the window's catalogue it
 * runs (`links.ts`, `askSettingsAction`), by the row's id.
 */
export type GroupLink = { label: string; action: string };

/**
 * **A Settings collection** (ST-3, the spec on #1221, V91e): a list of entries in a settings file
 * — `[[forge]]` blocks — that the group adds to and takes from. Declared as data like the rest
 * of a group; the driver writes it (`driver.ts`'s `entry`), through the core's one function per
 * collection, which keeps every rule (V91l): the window checks nothing itself.
 *
 * - **Each entry** is a heading with its Remove, over the rows of its own settings (by id, from
 *   the group's `settings`, so the filter and the per-key writes are a group's as ever).
 * - **Add** opens an inline form of the {@link EntryField}s, as setting rows; the core's refusal
 *   of a field is said under that field, and the form keeps what was typed.
 * - **A refused Remove** names what uses the entry, each with a link to the group it is changed
 *   in; nothing cascades. A written add or remove has the one-level Undo, which is the inverse
 *   operation through the same core function (D-ST3-i).
 *
 * The entries, their identities and labels are the core's (`SettingsFile.entries`): the window
 * computes none of them.
 */
export type Collection = {
  /** The level's name for the collection, which its writes are sent as: `forges`. */
  name: string;
  /** What one entry is called, in Add and Remove's words: `forge`. */
  noun: string;
  /** The text of the collection's file the entries were drawn from (`null`: not there): what
   *  an Add or a Remove pressed now is sent against, so it is refused if the file moved. */
  base: string | null;
  entries: readonly CollectionEntry[];
  /** The Add form's fields, in order. */
  fields: readonly EntryField[];
  /** Whether Add is offered here (the default). An entry's own page holds that entry alone,
   *  with no Add: that is the collection's group's (ST-4). */
  adds?: boolean;
  /** Whether each entry offers Rename (ST-4, V91k): refused, naming them, while anything uses
   *  the entry. The field it renames is the Add form's `name`. */
  renames?: boolean;
  /** The group the collection's writes are kept under — its Undo and its refusals — when that
   *  is not the group drawing it: an entry's page keeps them with its collection's group, so a
   *  Remove there is undone where the person lands (ST-4). */
  home?: string;
  /** The address of the page an entry called `name` has, for a collection whose entries have
   *  pages of their own (ST-4): where a rename goes to. */
  pageOf?: (name: string) => string;
  /** How many of the project's open chats run on `entry` now (#1290), asked as its Rename or
   *  Remove is pressed: the window's own record, so a chat that is not open is not counted. A
   *  count that cannot be read is none. */
  running?: (entry: CollectionEntry) => Promise<number>;
  /** **Drawn as a table of hosts** (#2919, R65–R74): Your hosts, many rows each with its status,
   *  under a bar with its filter, Confirm all and Add host. */
  table?: "hosts";
};

/** One entry of a collection. */
export type CollectionEntry = {
  /** The core's identity for it: what a remove is sent as. Opaque, and different once the entry
   *  moved or changed (D-ST3-j). */
  id: string;
  /** What the entry is called, by the core: its heading, and what Remove and its Undo name. */
  label: string;
  /** The ids of the group's settings that are this entry's keys. */
  settings: readonly string[];
  /** The address of the entry's own page, when it has one and is not drawn on it (ST-4): its
   *  heading opens it. */
  page?: string;
  /** The entry's name, as Rename starts from it (ST-4). */
  name?: string;
  /** Whether it waits for Confirm (#1341): your own sandbox host, not yet confirmed here. */
  confirm?: boolean;
  /** Its status, where its collection says one beside each entry (R66): your own hosts, each
   *  "Waiting for you" until confirmed here, then "Confirmed". */
  status?: "waiting" | "confirmed";
  /** A sentence that describes the entry, under its heading: why a profile's icon is its monogram
   *  (#3137). */
  says?: string;
  /** A host's own words, as the file writes it, without what its label adds ("not yet
   *  confirmed"): what a hosts table shows and finds it by (R65). */
  host?: string;
  /** When, in seconds since 1970, and by what one of your own hosts was added on this machine,
   *  where the core records it (#6172, R65): Settings' Add (`you`) or a block's Allow (`block`).
   *  None for a host added before the record existed. */
  added?: HostAdded;
};

/** When, in seconds since 1970, and by what one of your own hosts was added (#6172). */
export type HostAdded = { at: number; by: "you" | "block" };

/** One field of a collection's Add form, written to the entry's key `field`. */
export type EntryField = {
  field: string;
  label: string;
  help: string;
  /** `text` is one line, `choice` a closed set, `lines` one entry per line. */
  kind: "text" | "choice" | "lines";
  choices?: readonly string[];
  /** What the field holds when the form opens. */
  initial?: string;
  /** The core's check of what is typed, asked as it is typed (#1405): why the text is refused,
   *  or `null`. Said under the field; Add still asks the core, which decides. */
  check?: (typed: string) => Promise<string | null>;
};

/**
 * **A group of a page** (#2919, R60, R61): its title, its one line, and whether it is rarely used,
 * so folded until it is opened. A page draws its settings that have none first, then each
 * group in the order its first setting comes.
 */
export type PageSection = { label: string; help?: string; rarely?: true };

/** What every setting has: its stable address (`<group id>.<setting>`), label and help, and the
 *  group of its page it is drawn in, if any. */
type Named = { id: string; label: string; help: string; section?: PageSection };

/**
 * **Which settings file a value is kept in**: the project's `charter.toml` (`shared`) or
 * `charter.local.toml` (`local`), or a workspace's `workspace.json` (`workspace`, SE-20).
 */
export type SettingsFileId = SettingsWhich | "workspace";

/**
 * **A setting kept in a settings file** (SE-17): the key it is at and the file it is kept in,
 * how its control is drawn, how it reads its value out of the file, and the edits a new value
 * makes. Every value is text while it is typed or picked; `edits` is where it becomes a key, so
 * a setting whose value spans keys (a profile's environment) still writes only its own.
 *
 * `file` is the file a value goes to while no file holds one. A `movable` setting's value may be
 * kept in either of the project's two files (SE-18, V89d): its row offers "Move to…", which moves
 * the value between them, and the value in force is `charter.local.toml`'s where it holds one
 * (Local overrides Shared key by key).
 */
export type FileSetting = Named & {
  file: SettingsFileId;
  /** **Where `file` is and who sees it**, in a sentence: "Kept in charter.toml, which your team
   *  sees." Said once, in its group's header, and never under the setting (DS-8, #1840). */
  kept?: string;
  /** Kept in either `charter.toml` or `charter.local.toml`, as the person chooses (SE-18). Only a
   *  key both files' readers read is: never one only the Local file may hold (profiles, the
   *  environment passed to chats, the default profile), nor one only the Shared file may. */
  movable?: boolean;
  key: SettingsStep[];
  /** `text` is one line, `choice` a closed set, `lines` one entry per line, and `colour` a
   *  closed set whose `custom` pick is a `#rrggbb` of the operator's own (a workspace's);
   *  `checks` any of a few boxes, held as one entry per line, and `status` a line of text with
   *  at most one button (#1340). */
  kind: "text" | "choice" | "lines" | "colour" | "checks" | "status";
  choices?: readonly string[];
  /** A `text` that takes a count, so a touch keyboard offers digits. */
  numeric?: true;
  /** A `checks`' boxes, in the order they are drawn and written. */
  options?: readonly Option[];
  /** What a `status` says while the value is `value` (empty: no file sets it). */
  status?: (value: string) => string;
  /** A `status`'s one button, offered while no file sets the value: its label, and the value
   *  it writes. */
  turnOn?: { label: string; value: string };
  /** A `status`'s button to the page that changes what it says, drawn whatever the value. */
  goTo?: { label: string; onPress: () => void };
  /** What a `choice`'s empty option says; none is offered without it. */
  unset?: string;
  /** What a `choice` shows for each of its values, when that is not the value itself. */
  labels?: Readonly<Record<string, string>>;
  read: (file: Shown) => string;
  /** The edits `draft` makes to `file`, the file it was typed over. */
  edits: (draft: string, file: Shown) => SettingsEdit[];
  /**
   * **Turned on here and never taken back here** — the sandbox (ADR 0067, D-SE17g): no Undo is
   * offered for it, since what it would write back is "not set" or a value read as less
   * confining, and its empty option is not drawn while a write of it is pending.
   */
  oneWay?: boolean;
  /**
   * **A picker over one of the project's collections** (ST-1, #1225): `choices` are what the
   * project has — undefined until the core has listed them — and the picker offers New… for it.
   */
  names?: Entry;
  /** The core's sentence about this key as the file stands — a value that names nothing — said
   *  beside the setting until it is replaced. */
  standing?: string;
  /** What the row's reset is called, where "Reset" alone would hide what it does (#1197). */
  resets?: string;
  /** A key kept only until every machine has moved off it: badged "deprecated" (R62). */
  deprecated?: true;
  /** An on/off key's value in force while no file at the row's level holds it: the row is a
   *  switch, and Reset takes the key back to not set (#1865; `fileControls.ts`'s `Control`). */
  inForce?: boolean;
  /** An on/off key whose value in force is still being read: a placeholder while no file at
   *  the row's level holds it (#1875; `fileControls.ts`'s `Control`). */
  reading?: true;
};

/**
 * **A setting kept in a store of its own** (SE-16): `useControl` is a hook — the row calls it
 * once per render, always the same one for a given setting — answering how to draw the control
 * (handed the row's ids, which tie it to the label and the help) and, when the value can go
 * back, the reset. That is how a value in a store of its own (a text size, your editor) reads it
 * and redraws when it changes elsewhere.
 */
export type LiveSetting = Named & {
  /**
   * **What the row writes** (#1759), which decides whether it stays on in a read-only project,
   * whose committed files purlis does not write:
   * - `"nothing"`: it only shows, or links elsewhere;
   * - `"this machine"`: only this machine's own stores, never a project file;
   * - `"local"`: the project's local file, on where that file is (the Project level);
   * - `"per control"`: some of each, and the row turns off each control that writes a committed
   *   file itself, with the project's sentence as why (`useReadOnlySaid`).
   *
   * Absent, the row does not say, and it is off on a read-only project: it fails closed.
   */
  writes?: "nothing" | "this machine" | "local" | "per control";
  /**
   * **A row shown only while another row has a value** (#5695): a hook, called once per render
   * like `useControl`, answering whether the row is drawn now. Always send means something only
   * while Agent drafts is allowed, so it is drawn only then. Absent, the row is always drawn. A
   * filter still finds the row by its words; it is drawn when the hook says so.
   */
  useShown?: () => boolean;
  /**
   * **Whether this build has no such row** (#10707), asked outside a render by what lists settings
   * without drawing them ({@link notYet}), where only a running build can say. Its `useShown`
   * says the same of the page.
   */
  absent?: () => boolean;
  useControl: () => {
    control: (ids: RowIds) => ReactNode;
    /** What is said under the label in place of `help`, where only a running build can say it
     *  (whom Usage data goes to, #10708). A search still finds the row by `help`. */
    help?: string;
    reset?: Reset;
    /** The control is a group of controls (a radio group): see `SettingRow`'s `grouped`. */
    grouped?: boolean;
    /** Its control takes the page's whole width: see `SettingRow`'s `wide`. */
    wide?: boolean;
    /** Why the last thing done here was refused, in the core's words: said beside it. */
    error?: readonly string[];
    /** Puts back what the last thing done here changed, while that is the one Undo on offer. */
    undo?: () => void;
    /**
     * **Held by another level** (#5696): the level whose value this row cannot change, in a word
     * or two (`label`: Project), and why, in a sentence (`says`). Drawn as the row's badge, with
     * the sentence in its tooltip and as the control's description; the control is drawn
     * read-only, or with only what the level leaves in reach. Absent, nothing holds the row.
     */
    heldBy?: Badge;
  };
};

export type Setting = FileSetting | LiveSetting;

/**
 * **The `useShown` of a row for what this build does not do yet** (#10505): never drawn. The
 * palette and the search of other levels list settings without drawing them, so they ask
 * {@link notYet} instead. The change that turns the feature on takes this off its row.
 */
export const useNotYet = (): boolean => false;

/** Whether `setting` is hidden by {@link useNotYet} (#10505), or this build has none of it
 *  (`absent`, #10707): listed and found nowhere. */
export const notYet = (setting: Setting): boolean =>
  !inAFile(setting) && (setting.useShown === useNotYet || setting.absent?.() === true);

/** Whether `setting` is declared over a file, rather than drawn by a hook of its own. */
export function inAFile(setting: Setting): setting is FileSetting {
  return "edits" in setting;
}

/** A level the switcher can offer, and the groups it holds (`CONTEXT.md`, **Level**). */
export type Level = "you" | "project" | "workspace" | "persona";

/** What the switcher calls each level, in its order. */
export const LEVELS: readonly { id: Level; label: string }[] = [
  { id: "you", label: "You" },
  { id: "project", label: "Project" },
  { id: "workspace", label: "Workspace" },
  { id: "persona", label: "Persona" },
];

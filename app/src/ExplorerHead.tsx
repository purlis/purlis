// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The narrowed head** (N2.1 #8179; design UI.6, UI.8; D8.9, D8.13, D11.5, D13.3; R-380, R-381,
 * R-382, R-438, R-439, R-455's later part): while Files is narrowed, the Explorer's one compact head,
 * which names the place once and says what a new chat will do there.
 *
 * - **The title row**: "Only <name>" after a branch or folder mark, the name cut at a word's end by
 *   measured width (L2's `CutWords`, no CSS ellipsis); the count of chats in this place, which
 *   opens them, its room kept when there are none; and Collapse all. No head-beside (D8.13).
 * - **Line two**: "<repo> · ↑N ↓N · N changes", then Merge into main, Mark done and Copy branch
 *   name; a repo's own folder reads "on main" and has none of the three (D4.8).
 * - **Line three**: New chat here, then Whole workspace, the room for its Esc cap kept.
 *
 * All of it on one quiet surface down to a rule, the `explorer-head` family's (`ui/explorer-head`),
 * whose hover and pressed steps its buttons take. Every control is the real `Button`, `IconButton`
 * and `Menu`: none is drawn here (R-455).
 */
import { useId, type ReactNode } from "react";
import {
  ChevronsDownUp,
  CircleCheck,
  Copy,
  FolderGit2,
  GitBranch,
  GitMerge,
  MessageSquare,
  Plus,
} from "lucide-react";
import type { Catalogued, Offer } from "./actions";
import { chatCountSaid, factsSaid, ONLY, titleNamed, type Facts, type HeadKind } from "./headWords";
import { Button, ButtonRow, IconButton } from "./ui/button/Button";
import { CutRoom, CutWords } from "./ui/list/CutWords";
import type { Measure } from "./ui/list/wordCut";
import { Menu, MenuItem, MenuTrigger } from "./ui/menu/Menu";
import { PanelTitle } from "./ui/panel/Panel";
import { HeadPart, HeadSurface } from "./ui/explorer-head/ExplorerHeadSurface";

/** A chat working in the narrowed place, as the count's menu lists it. */
export interface ChatHere {
  session: number;
  name: string;
}

export interface ExplorerHeadProps {
  kind: HeadKind;
  /** What the place is called: the branch, or a repo's own folder's repo. */
  name: string;
  repo: string;
  /** The branch folder, `null` for a repo's own folder. */
  piece: string | null;
  /** The branch git has checked out there: what Copy branch name copies, and what a repo's own
   *  folder is "on"; "" on a detached HEAD, where Copy branch name copies nothing. */
  branch: string;
  /** Line two's counts, as far as they are read. */
  facts: Pick<Facts, "apart" | "changes">;
  /** Why a count could not be read, said after the facts as an alert. */
  trouble?: string;
  /** The catalogue, for Merge into main and Mark done (`worktree.merge:`, `worktree.done:`). */
  offers: Catalogued;
  onPress: (offer: Offer) => void;
  /** The chats working in this place. */
  chats: readonly ChatHere[];
  /** One of them chosen from the count's menu: it comes forward. */
  onOpenChat?: (session: number) => void;
  onCollapseAll: () => void;
  /** New chat here (N3 makes it start the chat there). */
  onNewChatHere?: () => void;
  /** Whole workspace: Files widens. */
  onWholeWorkspace: () => void;
  /** The measure the name is cut with: the seam a test hands one through. */
  measure?: Measure;
}

export function ExplorerHead({
  kind,
  name,
  repo,
  piece,
  branch,
  facts,
  trouble,
  offers,
  onPress,
  chats,
  onOpenChat,
  onCollapseAll,
  onNewChatHere,
  onWholeWorkspace,
  measure,
}: ExplorerHeadProps) {
  const counted = chatCountSaid(chats.length, kind);
  // The place is named once, by its title: the head's region takes the title's name (#8810).
  const titled = useId();
  const Mark = kind === "folder" ? FolderGit2 : GitBranch;
  return (
    <HeadSurface aria-labelledby={titled}>
      <HeadPart part="title-row">
        <PanelTitle id={titled} aria-label={titleNamed(name, repo)} className="side-title">
          <Mark className="node-icon" aria-hidden="true" data-mark={kind} />
          <HeadPart part="name">
            <span aria-hidden="true">{`${ONLY} `}</span>
            <CutRoom measure={measure}>
              <CutWords text={name} less={0} />
            </CutRoom>
          </HeadPart>
        </PanelTitle>
        {/* The count's room is kept with no chats, so the title is cut the same (R-439). */}
        <HeadPart part="count" empty={false /* PROBE: unit "draws no count" */}>
          {counted !== undefined && (
            <MenuTrigger>
              <Button
                size="sm"
                variant="ghost"
                aria-label={counted}
                tooltip={counted}
                icon={<MessageSquare className="node-icon" aria-hidden="true" />}
              >
                {String(chats.length)}
              </Button>
              <Menu
                aria-label={`Chats in ${name}`}
                onAction={(key) =>
                  onOpenChat?.(Number(key) + 1 /* PROBE: unit "brings a chat forward" */)
                }
              >
                {chats.map((chat) => (
                  <MenuItem key={chat.session} id={String(chat.session)}>
                    {chat.name}
                  </MenuItem>
                ))}
              </Menu>
            </MenuTrigger>
          )}
        </HeadPart>
        <IconButton
          size="sm"
          variant="ghost"
          aria-label="Collapse all folders"
          tooltip="Collapse all folders"
          onPress={onCollapseAll}
          icon={<ChevronsDownUp className="node-icon" aria-hidden="true" />}
        />
      </HeadPart>
      <HeadPart part="line">
        <p className="ui-text-meta" data-part-of="facts">
          {factsSaid({ repo, kind, ...facts, on: kind === "folder" ? branch : undefined })}
          {trouble !== undefined && <span role="alert">{` · ${trouble}`}</span>}
        </p>
        {piece !== null && (
          <HeadPart part="line-end">
            {offered(
              offers,
              `worktree.merge:${repo}/${piece}`,
              "Merge into main",
              GitMerge,
              onPress,
            )}
            {offered(offers, `worktree.done:${repo}/${piece}`, "Mark done", CircleCheck, onPress)}
            <IconButton
              size="sm"
              variant="ghost"
              aria-label="Copy branch name"
              tooltip={
                branch === ""
                  ? "Copy branch name\nNo branch is checked out here: HEAD is detached."
                  : `Copy branch name\n${branch}`
              }
              isDisabled={branch === ""}
              onPress={() => void navigator.clipboard?.writeText(branch).catch(() => undefined)}
              icon={<Copy className="node-icon" aria-hidden="true" />}
            />
          </HeadPart>
        )}
      </HeadPart>
      <HeadPart part="line">
        {/* A row that wraps (D28.30): at twice the text its buttons go onto a second line, and a
            label wider than the head breaks over lines, never clipped (WCAG 1.4.4, 1.4.10). */}
        <ButtonRow size="sm">
          <Button
            size="sm"
            onPress={() => onNewChatHere?.()}
            icon={<Plus className="node-icon" aria-hidden="true" />}
          >
            New chat here
          </Button>
          {/* Its Esc cap's room is kept; N2.2 draws the cap while the keyboard is in Files. */}
          <Button size="sm" variant="ghost" shortcut="Esc" shortcutOff onPress={onWholeWorkspace}>
            Whole workspace
          </Button>
        </ButtonRow>
      </HeadPart>
    </HeadSurface>
  );
}

/** **Merge into main or Mark done**, as the catalogue offers it: pressed as the row menu presses
 *  it, drawn with why where it cannot run now, and drawn waiting where it is not offered yet. */
function offered(
  offers: Catalogued,
  id: string,
  label: string,
  Icon: typeof GitMerge,
  onPress: (offer: Offer) => void,
): ReactNode {
  const offer = offers.get(id);
  return (
    <IconButton
      size="sm"
      variant="ghost"
      aria-label={label}
      tooltip={offer === undefined ? label : offer.available ? label : `${label}\n${offer.reason}`}
      isDisabled={offer === undefined || !offer.available}
      onPress={() => offer !== undefined && onPress(offer)}
      icon={<Icon className="node-icon" aria-hidden="true" />}
    />
  );
}

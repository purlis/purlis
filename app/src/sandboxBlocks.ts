// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What each chat's sandbox blocked, until the operator puts it away** (#1338).
 *
 * A chat's hook reads a block in what a command came back with, sorts it into an operation and
 * the kind of path or host, and the core sends `chat-sandbox-blocked`, which carries those words
 * and the sentence about them and nothing else: no path, argument, host or output. This keeps
 * them per chat, for the Notice on its tab. **In memory only**: the core kept its own count for
 * `purlis doctor`, and a relaunch starts with none to show.
 *
 * One block per operation and kind per chat — a command that failed on a hundred files is one
 * pattern — and at most {@link AT_MOST_PER_CHAT}, the oldest going first.
 *
 * **Several hosts refused at once are one Notice** (#1637). The core sends one block for each
 * host it named; a host that arrives while the chat holds a block of the same operation and kind
 * joins it ({@link HeldBlock.hosts}), so the person reads and answers every host in one place.
 * Each host is still answered, and held by the app, on its own ({@link eachHost}). A host a
 * brokered command's sandbox refused joins only the hosts refused while the same vault ran
 * (#1353), so no Notice says a vault ran for a host it did not.
 */
import { useCallback, useEffect, useState } from "react";
import { dequal } from "dequal";
import { listen } from "./here";
import { asksMoved } from "./asks";
import { marked, markOf } from "./invisible";
import { commands, type BlockShown, type ChatBlocked, type PlaneId, type Shown } from "./bindings";

/** The most blocks one chat holds at once. */
export const AT_MOST_PER_CHAT = 5;

/** The most hosts one block lists, the oldest going first: as many as one result yields. */
export const AT_MOST_HOSTS = 8;

/**
 * A block as the window holds it: the core's, and for a block that names its host, every host
 * refused under its operation and kind while it was up, oldest first. Its `target` is the first
 * of them. `joined` is when a host last joined it (`performance.now()`, a clock that only goes forward), held with the block so
 * the Notice's guard on a press just after a host joined survives the Notice being drawn again.
 */
export type HeldBlock = ChatBlocked & {
  readonly hosts?: readonly string[];
  readonly joined?: number;
};

/** Each chat's blocks, by session, newest last. */
export type Blocks = Readonly<Record<number, readonly HeldBlock[]>>;

/**
 * **What a block names, as a grant matches it**, the core's rule (`taskblocks::normalised`): a
 * host lowered, without a trailing dot and without the default port (`:443`, `:80`); a folder
 * as the core offered it.
 */
export function matched(offer: GrantedOffer, target: string): string {
  if (offer !== "host") return target;
  const host = target
    .trim()
    .toLowerCase()
    .replace(/:(443|80)$/, "");
  return host.endsWith(".") ? host.slice(0, -1) : host;
}

/** Whether `block` offers Allow on a host its report named: one several may join. */
const namesAHost = (block: ChatBlocked) =>
  block.offer === "host" && !block.ours && block.target !== null;

/**
 * **The key of the Notice drawing `block`**: one Notice for a block listing hosts however its
 * hosts change (the first can be dropped at the bound or answered), so what it holds (the
 * hosts allowed already, when one joined) is never lost while it is up (#1637).
 */
export function noticeKey(block: ChatBlocked): string {
  const who = block.ours ? "ours" : "chat";
  const what = namesAHost(block) ? "hosts" : `:${block.target ?? ""}`;
  const ran = block.vault === null || block.vault === undefined ? "" : `:vault:${block.vault}`;
  return `${block.operation}:${block.kind}:${who}:${what}${ran}`;
}

/** The vault a brokered command ran with when `block` was refused, or null (#1353). */
const vaultOf = (block: ChatBlocked) => block.vault ?? null;

const same = (one: ChatBlocked, other: ChatBlocked) =>
  one.operation === other.operation &&
  one.kind === other.kind &&
  one.ours === other.ours &&
  namesAHost(one) === namesAHost(other) &&
  vaultOf(one) === vaultOf(other);

/** The hosts `block` lists, oldest first; none for a block that names no host. */
export function hostsOf(block: HeldBlock): readonly string[] {
  if (!namesAHost(block) || block.target === null) return [];
  return block.hosts ?? [block.target];
}

/** `block` with its hosts written out, so one first told and one told again compare. */
const listed = (block: HeldBlock): HeldBlock => ({ ...block, hosts: hostsOf(block) });

/** `block` listing `hosts`: the first is its target. */
function listing(block: HeldBlock, hosts: readonly string[]): HeldBlock {
  return { ...block, target: hosts[0] ?? null, hosts };
}

/**
 * **Each host of `block` as a block of its own**, as the core holds and answers it: one per
 * host it lists, or `block` itself for one that names no host.
 */
export function eachHost(block: HeldBlock): ChatBlocked[] {
  const hosts = hostsOf(block);
  if (hosts.length === 0) return [block];
  return hosts.map((host): ChatBlocked => {
    const one: HeldBlock = { ...block, target: host };
    delete (one as { hosts?: readonly string[] }).hosts;
    return one;
  });
}

/** `block` without the hosts `of` lists, or nothing once none is left. */
function withoutHostsOf(block: HeldBlock, of: readonly string[]): HeldBlock | undefined {
  const gone = new Set(of.map((host) => matched("host", host)));
  const hosts = hostsOf(block);
  const left = hosts.filter((host) => !gone.has(matched("host", host)));
  if (left.length === hosts.length) return block;
  return left.length === 0 ? undefined : listing(block, left);
}

/**
 * `blocks` with `told` as its chat's newest, said once and within the bound. A host joins the
 * block of its operation and kind that is up, which then offers Allow only at the levels every
 * host it lists may be allowed at (#1343).
 *
 * **`blocks` itself where `told` says nothing new**: a chat's sandbox can say one block many times
 * a minute, and a copy would draw everything that reads the blocks again for each.
 */
export function blocked(blocks: Blocks, told: ChatBlocked, now = performance.now()): Blocks {
  const held = blocks[told.session] ?? [];
  const was = held.find((one) => same(one, told));
  const mine = held.filter((one) => one !== was);
  let newest: HeldBlock = told;
  const joining = told.target;
  if (was !== undefined && namesAHost(told) && joining !== null) {
    const hosts = hostsOf(was);
    const known = hosts.some((host) => matched("host", host) === matched("host", joining));
    newest = {
      ...listing(told, known ? hosts : [...hosts, joining].slice(-AT_MOST_HOSTS)),
      levels: was.levels.filter((level) => told.levels.includes(level)),
      ...(known ? (was.joined === undefined ? {} : { joined: was.joined }) : { joined: now }),
    };
  }
  // The newest already, and the same but for how it lists its one host (`hostsOf`).
  if (was !== undefined && was === held[held.length - 1] && dequal(listed(was), listed(newest)))
    return blocks;
  return { ...blocks, [told.session]: [...mine, newest].slice(-AT_MOST_PER_CHAT) };
}

/**
 * `blocks` without chat `session`'s `block`. `exactly`: only while the chat's block is still
 * the one answered, naming the same host or folder; a newer one that arrived meanwhile stays
 * up, unanswered (#1508). A block listing hosts loses only the hosts `block` lists, whether
 * answered or put away: a host that joined it after it was drawn stays up (#1637).
 */
export function putAway(
  blocks: Blocks,
  session: number,
  block: HeldBlock,
  exactly = false,
): Blocks {
  const left = (blocks[session] ?? []).flatMap((one): HeldBlock[] => {
    if (!same(one, block)) return [one];
    if (namesAHost(one)) {
      const kept = withoutHostsOf(one, hostsOf(block));
      return kept === undefined ? [] : [kept];
    }
    return exactly && one.target !== block.target ? [one] : [];
  });
  const others = Object.fromEntries(
    Object.entries(blocks).filter(([held]) => Number(held) !== session),
  );
  return left.length === 0 ? others : { ...others, [session]: left };
}

/**
 * **What putting `block` away tells the core** (#1690): each host it lists, or the one thing
 * it names, as the block shown, so the asks registry stops listing what the person kept
 * blocked. It grants nothing; a block the core no longer holds is nothing to forget.
 */
export function forgotten(block: HeldBlock): BlockShown[] {
  if (block.offer !== "host" && block.offer !== "write") return [];
  return eachHost(block).map((one) => ({
    operation: one.operation,
    kind: one.kind,
    what: block.offer as "host" | "write",
    target: one.target ?? "",
  }));
}

/**
 * **The block chat `session` holds for what an ask showed** (#1692): of its operation and kind,
 * and naming that very host or folder, as only that one, so putting it away puts away nothing
 * else the block lists. Nothing where the window holds no such block.
 */
export function heldFor(blocks: Blocks, session: number, shown: BlockShown): HeldBlock | undefined {
  const block = (blocks[session] ?? []).find(
    (one) =>
      one.operation === shown.operation &&
      one.kind === shown.kind &&
      (hostsOf(one).length > 0
        ? hostsOf(one).some((host) => matched("host", host) === matched("host", shown.target))
        : one.target === shown.target),
  );
  if (block === undefined) return undefined;
  return hostsOf(block).length > 0 ? listing(block, [shown.target]) : block;
}

/**
 * **A block's target, drawn safely** (#1688, I-1; SK-51, #3202): a folder's name as the chat's
 * sandbox met it, with every character purlis's one rule hides on a line (one that turns the
 * text around, hides what follows, moves the cursor or only looks like a space) written as its
 * mark, `⟦U+XXXX⟧`, the core's one mark. A target is one line, so a line end or a tab in it is
 * marked too, where the registry's ask line folds it into a space (`asking::said_inertly`). A `⟦` the
 * name holds itself is marked too, `⟦U+27E6⟧`, so a name cannot spell a mark
 * (`dispatchgrant::inert`). What an Allow names is still the target itself: this is only what
 * is drawn.
 */
export function inertly(text: string): string {
  return text
    .split("\u27E6")
    .map((part) => marked(part, "marked"))
    .join(markOf("\u27E6"));
}

/** What a block's Allow can name: a host, a folder, a socket or a service (D-sock-1), a
 *  service on this Mac by its port (qw384), or a port on this Mac to listen on (#2019). The one
 *  list of them. */
export const GRANTED_OFFERS = ["host", "write", "socket", "service", "port", "listen"] as const;

export type GrantedOffer = (typeof GRANTED_OFFERS)[number];

/** Whether a block's Notice offers an Allow of something it names. */
export const isGrantedOffer = (offer: string): offer is GrantedOffer =>
  (GRANTED_OFFERS as readonly string[]).includes(offer);

/** Whether `block` is an ask (#1695): one of the chat's own work a grant can name, which the
 *  registry lists while the chat is held on it. */
export const isAnAsk = (block: ChatBlocked) => !block.ours && isGrantedOffer(block.offer);

/**
 * **The asks the registry lists for `block`** (#1695): a sandbox ask of the same chat, on the
 * same operation and kind, naming a host the block lists or the folder it names. What its
 * Notice draws from: while none is listed, the block is answered (here or anywhere) or not yet
 * held, and its Notice asks nothing.
 */
export function asksOf(block: HeldBlock, asks: readonly Shown[]): Shown[] {
  if (!isAnAsk(block)) return [];
  const hosts = hostsOf(block);
  const names = (target: string) =>
    hosts.length > 0
      ? hosts.some((host) => matched("host", host) === matched("host", target))
      : block.target === null
        ? target === ""
        : matched(block.offer as GrantedOffer, block.target) ===
          matched(block.offer as GrantedOffer, target);
  return asks.filter((ask) => {
    const path = ask.answer;
    if (ask.session !== block.session) return false;
    if (
      ask.source !== "sandbox-host" &&
      ask.source !== "sandbox-write" &&
      ask.source !== "sandbox-local"
    )
      return false;
    // An unnamed host's ask is answered in its chat: its key still names the block.
    const shown = path.via === "sandbox-block" ? path.shown : unnamedOf(ask.ask, block.session);
    return (
      shown !== undefined &&
      shown.operation === block.operation &&
      shown.kind === block.kind &&
      names(shown.target)
    );
  });
}

/** What an ask's key names, `block:<session>:<operation>:<kind>:<target>`, for an ask that
 *  carries no block of its own to answer. */
function unnamedOf(
  key: string,
  session: number,
): { operation: string; kind: string; target: string } | undefined {
  const prefix = `block:${session}:`;
  if (!key.startsWith(prefix)) return undefined;
  const [operation, kind, ...target] = key.slice(prefix.length).split(":");
  if (operation === undefined || kind === undefined) return undefined;
  return { operation, kind, target: target.join(":") };
}

/** What `plane`'s chats' sandboxes blocked, and how one is put away. */
export function useSandboxBlocks(plane: PlaneId | undefined): {
  blocks: Blocks;
  dismiss: (session: number, block: HeldBlock) => void;
  /** Puts `block` away only while it is still the chat's block, naming the same target. */
  answered: (session: number, block: HeldBlock) => void;
  /** **Another window put it away** (#5225), which told the core: this one only lets it go. */
  letGo: (session: number, block: HeldBlock) => void;
  /** **Another window handed these over** (#5225): held here too, each once. */
  take: (session: number, handed: readonly HeldBlock[]) => void;
} {
  // Held with the project it is about, so a window moved to another project shows none of the
  // last one's in the very render it moves.
  const [held, setHeld] = useState<{ plane?: PlaneId; blocks: Blocks }>({ blocks: NONE });
  const blocks = held.plane === plane ? held.blocks : NONE;

  useEffect(() => {
    if (plane === undefined) return;
    let gone = false;
    let stop: (() => void) | undefined;
    void (async () => {
      try {
        const unlisten = await listen<ChatBlocked>("chat-sandbox-blocked", (event) => {
          if (gone || event.payload.plane !== plane) return;
          setHeld((was) => {
            const before = was.plane === plane ? was.blocks : NONE;
            const blocks = blocked(before, event.payload);
            // Said again and nothing new: the state held stands, so nothing is drawn for it.
            return blocks === before && was.plane === plane ? was : { plane, blocks };
          });
        });
        if (gone) unlisten();
        else stop = unlisten;
      } catch {
        // No window to listen in: a unit test, or a webview being torn down.
      }
    })();
    return () => {
      gone = true;
      stop?.();
    };
  }, [plane]);

  const dismiss = useCallback(
    (session: number, block: HeldBlock) => {
      setHeld((was) => ({ ...was, blocks: putAway(was.blocks, session, block) }));
      // Keep blocked, told to the core, so the block is no longer an ask (#1690).
      if (plane !== undefined)
        void Promise.all(
          forgotten(block).map((shown) =>
            Promise.resolve()
              .then(() => commands.forgetSandboxBlock(plane, session, shown))
              .catch(() => undefined),
          ),
          // The Inbox lists the same block (#1692): put away here, it goes there too.
        ).then(() => asksMoved(plane));
    },
    [plane],
  );
  const answered = useCallback(
    (session: number, block: HeldBlock) => {
      setHeld((was) => ({ ...was, blocks: putAway(was.blocks, session, block, true) }));
      if (plane !== undefined) asksMoved(plane);
    },
    [plane],
  );
  const letGo = useCallback((session: number, block: HeldBlock) => {
    setHeld((was) => ({ ...was, blocks: putAway(was.blocks, session, block) }));
  }, []);
  const take = useCallback(
    (session: number, handed: readonly HeldBlock[]) => {
      setHeld((was) => ({
        ...was,
        plane,
        blocks: handed.reduce(
          (now, one) =>
            (now[session] ?? []).some((held) => noticeKey(held) === noticeKey(one))
              ? now
              : blocked(now, one),
          was.plane === plane ? was.blocks : NONE,
        ),
      }));
    },
    [plane],
  );
  return { blocks, dismiss, answered, letGo, take };
}

/** No blocks. */
const NONE: Blocks = {};

// PROTOTYPE (#10909, #11069), throwaway: never merged. A chat that works in another workspace than the one in front: the mark
// and the words of its place, the same in a pane's head, a tab, an ask and a menu.
import type { CSSProperties } from "react";
import { tinted } from "../calm/themes";
import { COLOURS, WORKSPACES } from "../world";
import type { Chat } from "./data";
import { frontOf, get, openChat, takeHome, wsOf, type S } from "./store";
import { useAll, useLook, type Row } from "./ui";

export const colourOfWs = (ws: string) => COLOURS[WORKSPACES.indexOf(ws)] ?? null;
/** The workspace's own mark; hollow where it has no colour. */
export function Dot({ ws }: { ws: string }) {
  const { theme } = useLook();
  const colour = colourOfWs(ws);
  return <i className="w-place-dot" aria-hidden="true" data-none={colour === null || undefined} style={colour === null ? undefined : tinted(theme, colour, ["accent.base"]) as CSSProperties} />;
}
/** Its place, where that is not the workspace in front. */
export const placeOf = (s: S, chat: Chat) => (chat.id.startsWith("page:") || chat.ws === wsOf(s) ? undefined : chat.ws);
/** Who asked for it, where that chat works somewhere else. */
export const askerOf = (s: S, chat: Chat) => { const from = chat.from === undefined ? undefined : s.chats[chat.from]; return from && from.ws !== chat.ws ? from : undefined; };
/** The chat it is under in the tree. */
const parentOf = (s: S, chat: Chat) => (chat.from === undefined ? undefined : s.chats[chat.from]);

/** In a pane's head: a press goes there. */
export function InPlace({ id }: { id: string }) {
  const s = useAll();
  const place = placeOf(s, s.chats[id]);
  return place ? <button type="button" className="w-in-place" aria-label={`In ${place}. Go there`} onClick={() => takeHome(id)}><Dot ws={place} /><span>in {place}</span></button> : null;
}
/** The asker's name before the chat's own, which leads back. */
export function AskedBy({ id }: { id: string }) {
  const s = useAll();
  const asker = parentOf(s, s.chats[id]);
  return asker ? <button type="button" className="w-asked-by" aria-label={`Asked for by ${asker.name}. Go there`} onClick={() => openChat(asker.id)}><span>{asker.name}</span> ›</button> : null;
}
/** In the head's second line, where there is no room for the asker before the name. */
export function ForWhom({ id }: { id: string }) {
  const s = useAll();
  const asker = parentOf(s, s.chats[id]);
  return asker ? <button type="button" className="w-for-whom" aria-label={`For ${asker.name}. Go there`} onClick={() => openChat(asker.id)}>for {asker.name}</button> : null;
}
/** Files and repos are of the workspace in front: said while the chat in front works in another one. */
export function WhoseFiles() {
  const s = useAll(), front = frontOf(s);
  const away = front !== undefined && s.chats[front] !== undefined && placeOf(s, s.chats[front]) !== undefined;
  return away ? <span className="w-whose"><Dot ws={wsOf(s)} /><span>in {wsOf(s)}</span></span> : null;
}
/** The same two ways as rows of a menu. */
export function placeRows(id: string): Row[] {
  const s = get(), chat = s.chats[id];
  if (!chat) return [];
  const place = placeOf(s, chat), asker = askerOf(s, chat);
  return [
    ...(place ? [{ id: "there", says: `Open in ${place}`, act: () => takeHome(id) }] : []),
    ...(asker ? [{ id: "asker", says: "Go to the chat that asked", act: () => openChat(asker.id) }] : []),
  ];
}

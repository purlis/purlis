// PROTOTYPE (#10909), throwaway: never merged. What the first chat lacks, said at its prompt, in the free rows under it: the
// program for it, or the code. And where it works, once it has both. It goes with the first words.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Button } from "../../src/ui/button/Button";
import { Working } from "../calm/Working";
import { terms } from "../notices/Term";
import { askFor } from "./dialogs";
import { set, say, stopSays, toTerminal, type First } from "./store";
import { useAll } from "./ui";

/** A copy is made; the chat itself stays where it started, so it is told what is there. */
export function addRepo(repo: string) {
  set((s) => ({ first: s.first && { ...s.first, code: "adding", repo } }));
  toTerminal();
  setTimeout(() => { set((s) => ({ first: s.first && { ...s.first, code: "added" } })); say(`Added the repo ${repo}`); }, 1800);
}
/** What becomes of the person's own folder; after a clone there was none before. */
const yours = (first: First | null) => (first?.cloned ? `The project is in ${first.folder}, on this Mac.` : "Your folder stays as it is.");
const PROGRAMS = ["Claude Code", "Codex"];
export function AtPrompt({ id }: { id: string }) {
  const { first, wrote, chats, versions } = useAll();
  const box = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const fresh = /:new\d+$/.test(id);
  // The project has no code: every new chat says so, not the first one alone.
  const mine = first && (first.chat === id || (fresh && ["none", "many", "adding", "folder"].includes(first.code))) ? first : null;
  // It stands two rows under the cursor, wherever that is.
  useLayoutEffect(() => {
    const on = box.current, term = terms.get(id);
    if (!on || !term) return undefined;
    let lift = -(parseFloat(on.parentElement!.style.getPropertyValue("--lift")) || 0);
    const place = () => {
      const grid = term.element?.querySelector(".xterm-screen")?.getBoundingClientRect(), all = on.parentElement!.getBoundingClientRect();
      if (!grid?.height) return;
      const now = term.buffer.active;
      // Where no row is free below, the screen gives way upwards, as under a chat that rests.
      const top = grid.top + lift - all.top + ((now.baseY + now.cursorY - now.viewportY + 2) * grid.height) / term.rows;
      const next = Math.max(0, Math.ceil(top + on.offsetHeight + 8 - all.height));
      if (next !== lift) { lift = next; on.parentElement!.style.setProperty("--lift", `${-lift}px`); }
      on.style.insetBlockStart = `${top - lift}px`;
      on.style.insetInlineStart = `${grid.left - all.left}px`;
    };
    place();
    const seen = [term.onRender(place), term.onResize(place)];
    return () => seen.forEach((one) => one.dispose());
  });
  useEffect(() => { const all = box.current?.parentElement; return () => { all?.style.removeProperty("--lift"); }; }, []);
  if (!mine && chats[id].doing === "Stopped by you") return <div ref={box} className="w-at-prompt"><p role="status"><span>{stopSays(chats[id])}</span></p></div>;
  if (!mine && fresh && !wrote[id]) return <div ref={box} className="w-at-prompt"><p><span>In {first?.repo ?? chats[id].ws}, on a new branch from main. {yours(first)}</span></p></div>;
  if (!mine || (wrote[id] && mine.code !== "none" && mine.code !== "many" && mine.code !== "adding" && mine.code !== "folder")) return null;
  const to = (next: Partial<First>) => set((s) => ({ first: s.first && { ...s.first, ...next } }));
  if (mine.harness === "missing") return (
    <div ref={box} className="w-at-prompt" data-box="" role="group" aria-label="No program for chats">
      <p role="status"><b>{busy ? `Installing ${busy}` : "No program for chats is on this Mac"}</b><span>{busy ? "Its own installer runs. It takes a minute or two." : "A chat runs one of these. Its maker's own installer is run, in a shell you can see."}</span></p>
      {busy ? <Working alone /> : <div>{PROGRAMS.map((one, at) => <Button key={one} size="sm" variant={at === 0 ? "secondary" : "ghost"} onPress={() => { setBusy(one); setTimeout(() => { to({ harness: "out" }); setBusy(null); toTerminal(); }, 2200); }}>Install {one}</Button>)}</div>}
    </div>
  );
  if (mine.harness === "out") return (
    <div ref={box} className="w-at-prompt" role="group" aria-label="Signed out">
      <p role="status"><b>Claude Code is signed out</b><span>Press Return in the terminal: its own sign-in opens in your browser. What you typed stays.</span></p>
      <div><Button size="sm" onPress={() => { to({ harness: "ready" }); say("Signed in to Claude Code"); toTerminal(); }}>I am signed in</Button></div>
    </div>
  );
  if (mine.code === "adding") return <div ref={box} className="w-at-prompt"><p role="status"><b><Working alone /> Adding {mine.repo}</b><span>A copy of it is made for this workspace.</span></p></div>;
  if (mine.code === "folder" && chats[id].at?.own) return wrote[id] ? null : <div ref={box} className="w-at-prompt"><p><span>On a branch of its own. Your folder gets its change when you merge it.</span></p></div>;
  if (mine.code === "folder" && versions) return wrote[id] && chats[id].state === "working" ? null : (
    <div ref={box} className="w-at-prompt" role="group" aria-label="Where it works">
      <p role="status"><span>It works in this folder itself. A version is kept before each change.</span></p>
      {versions.length > 1 && <div><Button size="sm" onPress={() => askFor({ is: "versions" })}>Versions</Button></div>}
    </div>
  );
  if (mine.code === "folder") return (
    <div ref={box} className="w-at-prompt" data-box="" role="group" aria-label="Where it works">
      <p role="status"><b>It works in this folder itself.</b><span>There are no versions to go back to.</span></p>
      <div><Button size="sm" onPress={() => askFor({ is: "versions" })}>Keep versions</Button></div>
    </div>
  );
  if (mine.code === "repo") return <div ref={box} className="w-at-prompt"><p><span>In {mine.repo}, on a new branch from main. {yours(mine)}</span></p></div>;
  if (mine.code === "added") return <div ref={box} className="w-at-prompt"><p role="status"><span>{mine.repo} is in this workspace. The chat can change it.</span></p></div>;
  return (
    <div ref={box} className="w-at-prompt" data-box="" role="group" aria-label="No code yet">
      <p role="status"><b>This chat has no code yet.</b><span>{mine.code === "many" ? "The folder holds these repos. Choose the one to work on." : "You can write to it. To change code it needs a repo."}</span></p>
      <div>{mine.code === "many" ? mine.repos.map((one) => <Button key={one} size="sm" onPress={() => addRepo(one)}>Add {one}</Button>) : <Button size="sm" onPress={() => askFor({ is: "repo" })}>Add a repo</Button>}</div>
    </div>
  );
}

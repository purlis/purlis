// PROTOTYPE (#10909), throwaway: never merged. The file, the persona, the vault and the browser as they stand in a pane, taken
// from 2606's `panes/Pages.tsx`, with the app's own words. What each knows is in the window's store, under `it`.
import { isFolder } from "./folder";
import { Placed } from "../one/placed";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowLeft, ArrowRight, Eye, EyeOff, Plus, RotateCw, Search } from "lucide-react";
import { TextEditor } from "../../src/editor/TextEditor";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { Mark } from "../calm/parts";
import { atRoot, get, say, set, startAs, type S } from "./store";
import { Icon, More, useAll, useLook } from "./ui";
import { groupsOf, way } from "../one/ways";
import { STAGING, textOf, VAULTS } from "./texts";

/** Typed in its row: `one/homes.tsx` puts itself here, as it reads this window's state and not the other way round. */
export const naming = { file: (_name: string) => {}, secret: (_id: string, _name: string, _beside: string[]) => {} };
export type VaultState = "waits" | "reads" | "open" | "locked";
export type It = {
  /** A secret's new name, by its first. */
  names?: Record<string, string>;
  /** The file's text, what is on disk, and that something else wrote there since. */
  text: string; saved: string; changed: boolean;
  /** Put back after a launch, a vault is read only when asked. */
  vault: VaultState;
  /** The other vaults, by name. */ vaults?: Record<string, VaultState>;
  /** The person has the browser. An agent was started by hand in the shell. */
  driving: boolean; byHand: boolean;
};
const FILE = [
  "import { moved } from \"./moved\";", "import type { Basket, Device } from \"./types\";", "", "export const VERSION = 3;", "",
  "/** Reads what this device kept, whatever version wrote it. */", "export function read(device: Device): Basket {", "  const kept = device.get(\"basket\");",
  "  if (kept === undefined) return empty();", "  if (kept.version < VERSION) return moved(kept);", "  return kept;", "}", "",
  "/** Nothing is asked of the shop until it is needed. */", "export function empty(): Basket {", "  return { version: VERSION, items: [], since: Date.now() };", "}", "",
  "export function keep(device: Device, basket: Basket): void {", "  device.set(\"basket\", { ...basket, version: VERSION });", "}", "",
].join("\n");
export const FRESH: It = { text: FILE, saved: FILE, changed: false, vault: "waits", driving: false, byHand: false };
export const putIt = (to: Partial<It>) => set((s) => ({ it: { ...s.it, ...to } }));
export const KEEP = "page:file:src/basket/keep.ts";
/** What is on disk of a file that was edited here, so that leaving it unsaved puts it back. */
const disk = new Map<string, string>();

export function FileIn({ id }: { id: string }) {
  const { it, texts } = useAll(), file = id.slice("page:file:".length), own = isFolder(get());
  const keeps = !own && id === KEEP, shown = keeps ? it.text : texts[file] ?? (own ? "" : textOf(file, atRoot(get())));
  // It takes the keyboard as it is; a checker looks for the word.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { const on = box.current?.querySelector<HTMLElement>(".cm-content"); if (on) on.tabIndex = 0; }, []);
  const change = (text: string) => own ? set((s) => ({ texts: { ...s.texts, [file]: text } })) : id !== KEEP ? (() => {
    if (!disk.has(id)) disk.set(id, shown);
    set((s) => ({ texts: { ...s.texts, [file]: text }, unsaved: [...s.unsaved.filter((one) => one !== id), ...(text === disk.get(id) ? [] : [id])] }));
  })() : set((s) => ({ it: { ...s.it, text }, unsaved: [...s.unsaved.filter((one) => one !== id), ...(text === s.it.saved ? [] : [id])] }));
  return <div ref={box} className="pg-edit"><TextEditor key={file} path={file} label={file.split("/").at(-1)!} text={shown} onChange={change} /></div>;
}
/** ⌘S, and Save in the head. A file that changed under the edit is never written over without a choice. */
export function save(id: string) {
  const { it, unsaved } = get();
  if (!unsaved.includes(id)) return;
  if (id === KEEP && it.changed) return say("Not saved: the file changed on disk. Compare the two first");
  if (disk.has(id)) disk.set(id, get().texts[id.slice("page:file:".length)] ?? "");
  set({ unsaved: unsaved.filter((one) => one !== id), ...(id === KEEP && { it: { ...it, saved: it.text } }) });
  say("Saved");
}
/** Closed without saving: the words go back to what is on disk. */
export const discard = (ids: string[]) => set((s) => ({ unsaved: s.unsaved.filter((one) => !ids.includes(one)), texts: { ...s.texts, ...Object.fromEntries(ids.filter((one) => disk.has(one)).map((one) => [one.slice("page:file:".length), disk.get(one)!])) }, ...(ids.includes(KEEP) && { it: { ...s.it, text: s.it.saved, changed: false } }) }));

const Fact = ({ name, children }: { name: string; children: ReactNode }) => <div className="pg-fact"><dt>{name}</dt><dd>{children}</dd></div>;
export function PersonaIn({ who }: { who: string }) {
  const s = useAll();
  const { theme } = useLook();
  const chats = s.order.map((id) => s.chats[id]).filter((one) => one.who === who && one.project === s.project).slice(0, 3);
  return (
    <div className="pg-text">
      <p>Looks after the project: what is asked for, what is decided, and what a new chat has to know.</p>
      <div className="pg-acts"><Button onPress={() => startAs(who)}>Start a chat as {who}</Button><Button variant="ghost" onPress={() => way.page("file", `personas/${who}/persona.md`)}>Edit</Button></div>
      {chats.length > 0 && <section aria-label="Chats that run as it"><h3>Chats that run as it</h3><ul className="pg-chats">{chats.map((one) => <li key={one.id}><Mark who={one.who} state={one.state} theme={theme} /><span>{one.name}</span></li>)}</ul></section>}
      <section aria-label="Its own"><h3>Its own</h3><dl className="pg-sheet"><Fact name="Memory">14 notes</Fact><Fact name="Skills">Review a pull request, Tidy the memory</Fact><Fact name="Vault">None</Fact><Fact name="May reach">docs.example.com</Fact></dl></section>
      <section aria-label="Starts with"><h3>Starts with</h3><dl className="pg-sheet"><Fact name="Harness">Claude Code</Fact><Fact name="Model">Claude Code's default</Fact><Fact name="Sandbox">On, with the project's hosts</Fact></dl><Placed row={117} said={`Saved. The next chat of ${who} starts on it.`} /></section>
    </div>
  );
}

/** How a vault stands now: each has its own state. */
export const vaultNow = (it: It, name: string): VaultState => (name === STAGING ? it.vault : it.vaults?.[name] ?? VAULTS[name]?.starts ?? "waits");
const putVault = (name: string, to: VaultState) => putIt(name === STAGING ? { vault: to } : { vaults: { ...get().it.vaults, [name]: to } });
export function VaultIn({ name: of }: { name: string }) {
  const { it } = useAll(), vault = vaultNow(it, of), secrets = VAULTS[of]?.secrets ?? [];
  const [asked, setAsked] = useState("");
  const [shown, setShown] = useState<string | null>(null);
  useEffect(() => { if (shown === null) return undefined; const timer = setTimeout(() => setShown(null), 30_000); return () => clearTimeout(timer); }, [shown]);
  if (vault !== "open") return (
    <div className="pg-say">
      {vault === "locked" ? <><b>{of} is locked</b><p>The 1Password app is locked. Unlock it there, then read the vault.</p></>
        : <><b>{of} was open when purlis last quit</b><p>Reading it uses its token, which macOS may ask you about, so purlis reads it only when you press Read.</p></>}
      <Button pending={vault === "reads"} pendingSays="Reading" onPress={() => { putVault(of, "reads"); setTimeout(() => putVault(of, "open"), 1200); }}>Read {of}</Button>
    </div>
  );
  const rows = secrets.map(([name, size, when]) => [it.names?.[name] ?? name, size, when, name] as const).filter(([name]) => name.toLowerCase().includes(asked.trim().toLowerCase()));
  return (
    <div className="pg-vault">
      <div className="pg-acts"><TextField type="search" size="md" icon={<Search aria-hidden="true" />} aria-label={`Search secrets in ${of}`} placeholder={`Search ${secrets.length} secrets`} value={asked} onChange={setAsked} /><Button icon={<Plus aria-hidden="true" />} onPress={() => way.go(92)}>Add</Button></div>
      {rows.length === 0 ? <p className="pg-none">Nothing in {of} matches “{asked.trim()}”.</p> : (
        <table className="pg-secrets">
          <thead><tr><th>Name</th><th>Value</th><th>Updated</th><th><span className="sr-only">Actions</span></th></tr></thead>
          <tbody>{rows.map(([name, size, when, was]) => (
            <tr key={was}>
              <th scope="row"><span className="pg-secret" data-secret={was}>{name}</span></th><td>{shown === name ? <code>example-value-{size}</code> : `${size} characters`}</td><td>{when}</td>
              <td><Icon size="sm" aria-label={shown === name ? `Hide ${name}` : `Show ${name} for 30 seconds`} icon={shown === name ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />} onPress={() => setShown(shown === name ? null : name)} />
                <More label={`More for ${name}`} groups={[{ rows: [{ id: "copy", says: "Copy", act: () => say(`Copied the value of ${name}. It leaves the clipboard in 30 s`) }] }, ...groupsOf("secret", { name, id: was })]} /></td>
            </tr>
          ))}</tbody>
        </table>
      )}
    </div>
  );
}
export function BrowserIn() {
  const { it: { driving } } = useAll();
  const [address, setAddress] = useState("shop.example.com/basket");
  const take = () => putIt({ driving: true });
  return (
    <div className="pg-browser">
      <div className="pg-address"><Icon aria-label="Back" icon={<ArrowLeft aria-hidden="true" />} onPress={take} /><Icon aria-label="Forward" icon={<ArrowRight aria-hidden="true" />} onPress={take} /><Icon aria-label="Reload" icon={<RotateCw aria-hidden="true" />} onPress={take} /><TextField size="md" aria-label="Address" value={address} onChange={setAddress} /></div>
      {/* A page of somebody else's, in its own light colours. */}
      <div role="region" tabIndex={0} className="pg-web" aria-label={driving ? "The page" : "The page. Click or type in it to take it over"} onClick={take} onKeyDown={(event) => { if (event.key.length === 1 || event.key === "Enter") take(); }}>
        <span><b>Your basket</b><span>Two cups, blue<i>18.00</i></span><span>Tea towel<i>7.50</i></span><span>Bread board<i>32.00</i></span><em>Go to payment</em></span>
      </div>
      {/* Always a line, so that the page stays where it is as it is taken over. */}
      <p>{driving ? "Press Done to give it back to the agent." : "Click or type in the page to take it over."}</p>
    </div>
  );
}
/** The one fact under each of their names. */
export function factIn(kind: "file" | "vault" | "browser" | "shell", { it, unsaved }: S, id: string) {
  if (kind === "file") return it.changed && id === KEEP ? "Changed on disk since your edit" : `${unsaved.includes(id) ? "Not saved, " : ""}${isFolder(get()) ? [get().first!.folder, ...id.slice("page:file:".length).split("/").slice(0, -1)].join("/") : id.slice("page:file:".length).split("/").slice(0, -1).join("/") || "At the top of the repo"}`;
  if (kind === "vault") { const name = id.slice("page:vault:".length), is = vaultNow(it, name), of = VAULTS[name]; return `Vault in ${of?.kind ?? "1Password"}, ${is === "open" ? `${of?.secrets.length ?? 0} secrets` : is === "reads" ? "reading" : is === "locked" ? "locked" : "not read yet"}`; }
  if (kind === "browser") return it.driving ? "You are driving, the agent is paused" : "Write the failing test first is using it";
  return it.byHand ? "Codex was started by hand here" : "Shell, no sandbox";
}

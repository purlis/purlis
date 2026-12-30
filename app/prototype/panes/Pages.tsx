// PROTOTYPE (#10909), throwaway: never merged. What stands in a pane that holds no chat. The app's own words.
import { useEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, Eye, EyeOff, Plus, RotateCw, Search } from "lucide-react";
import { TextEditor, type TextEditorHandle } from "../../src/editor/TextEditor";
import { Button } from "../../src/ui/button/Button";
import { TextField } from "../../src/ui/field/Field";
import { running, say, set, startChat, wsOf } from "../whole/store";
import { Mark } from "../calm/parts";
import { Icon, More, useAll, useLook } from "../whole/ui";
import { put, useMine, type Kind } from "./world";

export function Page({ kind }: { kind: Exclude<Kind, "shell"> }) {
  const Drawn = { file: File, persona: Persona, vault: Vault, browser: Browser, empty: Empty }[kind];
  return <Drawn />;
}

function File() {
  const { text } = useMine();
  const hold = useRef<TextEditorHandle>(null);
  // It takes the keyboard as it is; a checker looks for the word.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { const on = box.current?.querySelector<HTMLElement>(".cm-content"); if (on) on.tabIndex = 0; }, []);
  return <div ref={box} className="p-file"><TextEditor ref={hold} path="src/basket/keep.ts" label="keep.ts" text={text} onChange={(to) => put({ text: to })} /></div>;
}
/** ⌘S, and Save in the head. A file that changed under the edit is never written over without a choice. */
export function save() {
  put((was) => (was.changed ? {} : { saved: was.text }));
  say("Saved keep.ts");
}

function Persona() {
  const s = useAll();
  const { theme } = useLook();
  const chats = s.order.map((id) => s.chats[id]).filter((one) => one.who === "reviewer" && one.project === 0).slice(0, 2);
  return (
    <div className="p-page p-prose">
      <div className="p-acts"><Button onPress={startChat}>Start a chat as reviewer</Button><Button variant="ghost" onPress={() => say("Its definition opens in the editor")}>Edit</Button></div>
      <p>Reads a change before it lands: what it breaks, what nobody asked for, and what a test would not see. Says what it found and never mends it.</p>
      <h3>Chats that run as it</h3>
      <ul>{chats.map((one) => <li key={one.id}><Mark who={one.who} state={one.state} theme={theme} /><span>{one.name}</span></li>)}</ul>
      <h3>Its own</h3>
      <dl><dt>Memory</dt><dd>14 notes</dd><dt>Skills</dt><dd>Review a pull request</dd><dt>Vault</dt><dd>None</dd><dt>May reach</dt><dd>docs.example.com</dd></dl>
    </div>
  );
}

const SECRETS = [["CARD_TEST_KEY", "32", "24 Dec"], ["DATABASE_URL", "118", "2 Dec"], ["MAIL_TOKEN", "64", "19 Nov"], ["MAP_TILES_KEY", "40", "3 Nov"], ["WEBHOOK_SECRET", "48", "3 Nov"]];
function Vault() {
  const { vault } = useMine();
  const [asked, setAsked] = useState("");
  const [shown, setShown] = useState<string | null>(null);
  useEffect(() => { if (shown === null) return undefined; const timer = setTimeout(() => setShown(null), 30_000); return () => clearTimeout(timer); }, [shown]);
  if (vault !== "open") return (
    <div className="p-page p-say">
      <b>Lantern staging was open when purlis last quit</b>
      <span>Reading it uses its token, which macOS may ask you about, so purlis reads it only when you press Read.</span>
      <Button aria-busy={vault === "reads"} aria-disabled={vault === "reads" || undefined} onPress={() => { if (vault === "reads") return; put({ vault: "reads" }); setTimeout(() => put({ vault: "open" }), 1200); }}>{vault === "reads" ? "Reading…" : "Read Lantern staging"}</Button>
    </div>
  );
  const rows = SECRETS.filter(([name]) => name.toLowerCase().includes(asked.trim().toLowerCase()));
  return (
    <div className="p-page">
      <div className="p-acts"><TextField type="search" size="md" icon={<Search aria-hidden="true" />} aria-label="Search secrets in Lantern staging" placeholder="Search 5 secrets" value={asked} onChange={setAsked} /><Button icon={<Plus aria-hidden="true" />} onPress={() => say("Adding a secret opens its form")}>Add</Button></div>
      {rows.length === 0 ? <p className="p-none">Nothing in Lantern staging matches “{asked.trim()}”.</p> : (
        <table className="p-secrets">
          <thead><tr><th>Name</th><th>Value</th><th>Updated</th><th><span className="p-hidden">Actions</span></th></tr></thead>
          <tbody>{rows.map(([name, size, when]) => (
            <tr key={name}>
              <th scope="row">{name}</th><td>{shown === name ? <code>example-value-{size}</code> : `${size} characters`}</td><td>{when}</td>
              <td><Icon size="sm" aria-label={shown === name ? `Hide ${name}` : `Show ${name} for 30 seconds`} icon={shown === name ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />} onPress={() => setShown(shown === name ? null : name)} />
                <More label={`More for ${name}`} groups={[{ rows: ["Copy", "Edit value", "Rename"].map((says) => ({ id: says, says, act: () => say(`${says}: ${name}`) })) }, { rows: [{ id: "delete", says: "Delete…", danger: true, act: () => say("Deleting asks first: there is no undo") }] }]} /></td>
            </tr>
          ))}</tbody>
        </table>
      )}
    </div>
  );
}

function Browser() {
  const { driving } = useMine();
  const [address, setAddress] = useState("shop.example.com/basket");
  const take = () => put({ driving: true });
  return (
    <div className="p-browser">
      <div className="p-address"><Icon aria-label="Back" icon={<ArrowLeft aria-hidden="true" />} onPress={take} /><Icon aria-label="Forward" icon={<ArrowRight aria-hidden="true" />} onPress={take} /><Icon aria-label="Reload" icon={<RotateCw aria-hidden="true" />} onPress={take} /><TextField size="md" aria-label="Address" value={address} onChange={setAddress} /></div>
      {/* A page of somebody else's, in its own light colours. */}
      <div role="region" tabIndex={0} className="p-web" aria-label={driving ? "The page" : "The page. Click or type in it to take it over"} onClick={take} onKeyDown={(event) => { if (event.key.length === 1 || event.key === "Enter") take(); }}>
        <span className="p-web-in"><b>Your basket</b><span>Two cups, blue<i>18.00</i></span><span>Tea towel<i>7.50</i></span><span>Bread board<i>32.00</i></span><em>Go to payment</em></span>
      </div>
      {/* Always a line, so that the page stays where it is as it is taken over. */}
      <p className="p-hint">{driving ? "Press Done to give it back to the agent." : "Click or type in the page to take it over."}</p>
    </div>
  );
}

function Empty() {
  const s = useAll();
  if (useMine().none) return (
    <div className="p-page p-say">
      <b>No workspaces yet</b>
      <span>A workspace holds the repos you work on and the chats about them.</span>
      <span className="p-acts"><Button variant="primary" onPress={() => say("Creating a workspace opens its form")}>Create a workspace</Button><Button variant="ghost" onPress={startChat}>New chat</Button></span>
    </div>
  );
  const n = running(s, true).filter((one) => one.ws === wsOf(s)).length;
  return (
    <div className="p-page p-say">
      <b>Nothing in this pane yet</b>
      <span>Drag a chat here from Chats, or start one. {n === 1 ? "1 chat is" : `${n} chats are`} running here.</span>
      <span className="p-acts"><Button variant="primary" onPress={startChat}>New chat</Button><Button variant="ghost" onPress={toShell}>New shell</Button></span>
    </div>
  );
}
/** The pane in front takes a shell where nothing was. */
function toShell() {
  set((s) => {
    const front = s.front[`${s.project}/${wsOf(s)}`];
    const swap = (tree: typeof s.tabs[0]["tree"], from: string): typeof tree => tree.kind === "chat" ? (tree.id === from ? { kind: "chat", id: "thing:shell" } : tree) : { ...tree, a: swap(tree.a, from), b: swap(tree.b, from) };
    return { tabs: s.tabs.map((one) => (one.id === front ? { ...one, tree: swap(one.tree, one.focus), focus: "thing:shell" } : one)) };
  });
}

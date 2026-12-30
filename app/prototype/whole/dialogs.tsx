// PROTOTYPE (#10909), throwaway: never merged. Dialogs with forms, on the app's own dialog, field and choice.
// One shape: the label over its field, 16 px between two fields, 4 px between a label and its field; a refused field
// says why under itself, and an answer that is off says why on the footer's line, where the summary stands.
import { useState, type ReactNode } from "react";
import { LeaveQuestion } from "../../src/UnsavedWorkQuestion";
import { AlertDialog, Dialog } from "../../src/ui/dialog/Dialog";
import { TextArea, TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { Checkbox } from "../../src/ui/choice/Checkbox";
import { Radio, RadioGroup } from "../../src/ui/choice/Radio";
import { Mark } from "../calm/parts";
import { SAID } from "../calm/Shape";
import { PERSONAS } from "../world";
import { closePane, get, panesOf, say, set, startChat, stopTree, tabOf, toTerminal, under, workspacesOf, wrote, wsOf } from "./store";
import { discard, KEEP, save } from "./things";
import { useAll, useLook } from "./ui";

export type Asked = { is: "start" } | { is: "end"; id: string } | { is: "workspace" };
export const askFor = (dialog: Asked) => set({ dialog });
const close = () => set({ dialog: null });

/** One thing to choose: its label over it, as the field family draws its own. */
const Choose = ({ label, children }: { label: string; children: ReactNode }) => <div className="dg-field"><span aria-hidden="true">{label}</span>{children}</div>;
const all = (list: readonly string[]) => list.map((one) => ({ value: one, label: one }));

const MODELS: Record<string, string[]> = { "Claude Code": ["Claude Code's default", "Opus", "Sonnet"], Codex: ["Codex's default"], "A shell": [] };
function Start() {
  const [who, setWho] = useState("steward");
  const [harness, setHarness] = useState("Claude Code");
  const [model, setModel] = useState("Claude Code's default");
  const [where, setWhere] = useState("mac");
  const [first, setFirst] = useState("");
  const [steps, setSteps] = useState(false);
  const models = MODELS[harness];
  const why = where === "runner-2" ? "runner-2 does not answer. Choose this Mac or runner-1." : steps && !first.trim() ? "Steps need first words to start from." : undefined;
  const start = () => {
    close();
    startChat(who);
    const id = tabOf(get())?.focus;
    if (id && first.trim()) wrote(id, first);
  };
  return (
    <Dialog title="Start a chat" subtitle={`In ${wsOf(get())}`} onClose={close} initialFocus="field" returnFocus={() => get().dialog !== null}
      summary={why ? <span className="dg-why" id="dg-why" role="status">{why}</span> : undefined}
      main={{ children: "Start", unavailable: why !== undefined, "aria-describedby": why && "dg-why", byReturn: false, byChord: true, onPress: () => { if (!why) start(); } }}>
      <div className="dg-form">
        <TextArea label="First words" value={first} onChange={setFirst} rows={3} placeholder="What is to be done? Leave it empty to write in the chat." />
        <div className="dg-two">
          <Choose label="Persona"><Select aria-label="Persona" value={who} options={all(PERSONAS)} onValueChange={setWho} /></Choose>
          <Choose label="Harness"><Select aria-label="Harness" value={harness} options={all(Object.keys(MODELS))} onValueChange={(to) => { setHarness(to); setModel(MODELS[to][0] ?? ""); }} /></Choose>
        </div>
        {/* It keeps its place where it is off, and says why. */}
        <Choose label="Model"><Select aria-label="Model" value={models.length ? model : ""} placeholder="A shell has no model" isDisabled={models.length === 0} options={all(models)} onValueChange={setModel} /></Choose>
        <RadioGroup aria-label="Where it runs" value={where} onChange={setWhere} className="dg-radios">
          <span className="dg-label" aria-hidden="true">Where it runs</span>
          <Radio value="mac">This Mac</Radio>
          <Radio value="runner-1" description="4 of 8 chats run there">runner-1</Radio>
          <Radio value="runner-2" description="No answer since 11:20">runner-2</Radio>
        </RadioGroup>
        <Checkbox isSelected={steps} onChange={setSteps} description="It writes a plan first and waits for your yes.">Start with steps</Checkbox>
      </div>
    </Dialog>
  );
}

function End({ id }: { id: string }) {
  const s = useAll();
  const { theme, choices } = useLook();
  const chat = s.chats[id];
  const live = [id, ...under(s, id)].map((one) => s.chats[one]).filter((one) => ["working", "needs", "stuck", "waiting"].includes(one.state));
  const end = () => {
    close();
    stopTree(id);
    const before = { chats: get().chats, order: get().order, tabs: get().tabs };
    if (tabOf(get()) && panesOf(tabOf(get())!.tree).includes(id)) closePane(id);
    set((now) => ({ order: now.order.filter((one) => one !== id), chats: { ...now.chats, [id]: { ...now.chats[id], state: "ended", doing: "Ended by you" } } }));
    say(`Ended: ${chat.name}`, before);
    toTerminal();
  };
  return (
    <AlertDialog title={`End ${chat.name}?`} onClose={close}
      description={<p>{live.length > 1 ? `${live.length} chats stop. What they wrote to files stays.` : "It stops. What it wrote to files stays."}</p>}
      main={{ children: live.length > 1 ? `End ${live.length} chats` : "End chat", variant: "danger", onPress: end }}>
      <ul className="dg-list" data-work={choices.work} aria-label="Chats that stop" tabIndex={live.length > 6 ? 0 : undefined}>
        {live.map((one) => <li key={one.id}><Mark who={one.who} state={one.state} theme={theme} /><span>{one.name}</span><small>{SAID[one.state]}</small></li>)}
      </ul>
    </AlertDialog>
  );
}

function NewWorkspace() {
  const s = useAll();
  const [name, setName] = useState("");
  const [error, refuse] = useState<string>();
  const make = () => {
    const to = name.trim();
    const no = !to ? "Give it a name." : !/^[a-z0-9-]+$/.test(to) ? "Use small letters, digits and hyphens." : workspacesOf(s).includes(to) ? `There is a workspace ${to} already.` : undefined;
    if (no) return refuse(no);
    close();
    say(`Made the workspace ${to}`);
  };
  return (
    <Dialog title="New workspace" subtitle={`In ${s.project === 0 ? "lantern" : "this project"}`} onClose={close} main={{ children: "Make it", onPress: make }}>
      <div className="dg-form">
        <TextField label="Name" value={name} error={error} help="Small letters, digits and hyphens" spellCheck={false} onChange={(to) => { setName(to); refuse(undefined); }} />
      </div>
    </Dialog>
  );
}

export function Dialogs() {
  const { dialog, leaving, chats, it } = useAll();
  if (leaving) {
    const { ids, go } = leaving;
    return <LeaveQuestion names={ids.map((id) => chats[id].name)} moved={ids.includes(KEEP) && it.changed} busy={false} onKeep={() => set({ leaving: null })} onDiscard={() => { set({ leaving: null }); discard(ids); go(); }} onSave={() => { set({ leaving: null }); ids.forEach(save); go(); }} />;
  }
  if (dialog === null) return null;
  return dialog.is === "start" ? <Start /> : dialog.is === "end" ? <End id={dialog.id} /> : <NewWorkspace />;
}
/** Asked only where something would stop: else closing a chat is a press with Undo. */
export const endAsks = (id: string) => [id, ...under(get(), id)].some((one) => ["working", "needs", "stuck"].includes(get().chats[one].state));

// PROTOTYPE (#10909), throwaway: never merged. The seven shapes every modal comes from (137), on the app's own dialog, field and
// list. Their words are data (`modals-data.ts`, read from today's app). The rules are those of "The shapes" in modals.md:
// a question and a destructive one start on what loses least, a grant is never found by Return, a refusal stands above the
// answers (a field's own under the field), and a second step is the same dialog with new words.
import { SEEN } from "./times";
import { useId, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Button } from "../../src/ui/button/Button";
import { AlertDialog, Dialog, DialogInPlace, type DialogAction } from "../../src/ui/dialog/Dialog";
import { TextArea, TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { Checkbox } from "../../src/ui/choice/Checkbox";
import { Radio, RadioGroup } from "../../src/ui/choice/Radio";
import { Switch } from "../../src/ui/choice/Switch";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../src/ui/list/Row";
import { MODALS, type Answer, type Face, type Field, type Listed, type Modal, type Shape } from "./mends";
import { formOf, keepForm } from "../whole/drafts";
import { ChevronRight, Upload } from "lucide-react";

/** The words were written for one name each; from its real place a modal has the name of what was pressed. */
const SKILL = "release-notes", SECRET = "LANTERN_API_KEY", POOL = "harbour", VAULT = "lantern-keys";
/** The sample's name in each question that is asked from a row: it gives way to the row's own. Each question of a menu that is on a row stands here. */
const NAMED: Record<number, string> = {
  14: "lantern", 16: "lantern", 17: "lantern", 66: "checkout-flow", 42: "Make the basket survive a reload", 67: "search-rewrite", 65: "checkout-flow",
  89: VAULT, 91: VAULT, 93: SECRET, 94: SECRET, 95: SECRET, 96: "APP_PASSWORD", 97: SECRET, 117: "reviewer", 118: "writer",
  100: POOL, 101: POOL, 102: POOL, 103: POOL, 104: POOL, 105: POOL, 106: POOL, 107: POOL, 108: POOL, 110: POOL, 111: POOL,
  124: "purlis-tidy-memory", 125: SKILL, 126: SKILL, 127: SKILL, 128: SKILL, 129: SKILL, 130: SKILL, 131: SKILL, 136: SKILL,
};
const called = <T,>(what: T, was: string, name: string): T => (typeof what === "string" ? what.replaceAll(was, name) : Array.isArray(what) ? what.map((one) => called(one, was, name)) : what !== null && typeof what === "object" ? Object.fromEntries(Object.entries(what).map(([key, one]) => [key, called(one, was, name)])) : what) as T;
export const modalOf = (row: number, name?: string): Modal | undefined => {
  const one = MODALS.find((one) => one.row === row);
  return one && name && NAMED[row] ? called(one, NAMED[row], name) : one;
};
/** What a list's box shows before it scrolls. */
const IN_SIGHT = 7;

/** What goes, or what is meant: its name, then its rows. */
export function Goes({ label, rows, fix, fixed = [] }: Listed & { fix?: (row: string) => void; fixed?: string[] }) {
  const box = useRef<HTMLUListElement>(null), [below, setBelow] = useState(0);
  const look = () => { const one = box.current; if (one) setBelow([...one.children].filter((row) => row.getBoundingClientRect().top > one.getBoundingClientRect().bottom - 8).length); };
  useEffect(look, [rows]);
  return (
    <section className="sh-list"><h3>{label}{rows.length > IN_SIGHT && <small> {rows.length} in all{below > 0 && `, ${below} below`}</small>}</h3>
      {rows.length > 0 && <ul ref={box} className="sh-rows" onScroll={look} tabIndex={rows.length > IN_SIGHT ? 0 : undefined} aria-label={label}>{rows.map((one) => <li key={one.text}><span>{one.text}</span>{fix && one.says === "Fix" ? fixed.includes(one.text) ? <small>Fixed</small> : <Button size="sm" aria-label={`Fix: ${one.text}`} onPress={() => fix(one.text)}>Fix</Button> : one.says && <small>{one.says}</small>}{one.files && one.files.length > 0 && <details><summary>{one.files.length} files</summary><ul>{one.files.map((file) => <li key={file}>{file}</li>)}</ul></details>}</li>)}</ul>}
    </section>
  );
}
/** A yes that ends, grants or sends wakes when the end of what it is about was in sight: every box that scrolls round it. */
export function useEnd(at: RefObject<HTMLElement | null>, on = true) {
  const [seen, setSeen] = useState(!on);
  useEffect(() => {
    if (!on) return undefined;
    const met = new WeakSet<Element>();
    const look = () => {
      const dialog = at.current?.closest('[data-scope="dialog"][data-part="root"], [role="dialog"], [role="alertdialog"]');
      if (!dialog) return;
      const boxes = [...dialog.querySelectorAll('[data-part="body"], .sh-rows, .dg-list')];
      for (const one of boxes) if (one.scrollTop + one.clientHeight >= one.scrollHeight - 12) met.add(one);
      setSeen(boxes.every((one) => met.has(one)));
    };
    look();
    const timer = setInterval(look, 150);
    return () => clearInterval(timer);
  }, [at, on]);
  return seen;
}
export const TO_END = "Scroll to the end to answer";
/** What a yes allows: label and value, whole and never folded away. */
export const Allows = ({ lists }: { lists: Listed[] }) => (
  <dl className="sh-allows">{lists.filter((one) => one.rows.length > 0).map((one) => <div key={one.label}><dt>{one.label}</dt><dd>{one.rows.map((row) => <span key={row.text}>{row.text}{row.says && <small>{row.says}</small>}</span>)}</dd></div>)}</dl>
);

export function OneField({ of, value, to, held, refused }: { of: Field; value: string; to: (value: string) => void; held: boolean; refused?: string }) {
  const help = of.help || undefined;
  // A code is given by somebody else: it is read and copied, never typed over.
  if (of.kind === "code") return <div className="dg-field"><span aria-hidden="true">{of.label}</span><p className="wi-code" aria-label={`${of.label}: ${[...value].join(" ")}`}>{value}</p>{help && <p className="sh-help">{help}</p>}</div>;
  if (of.kind === "tick") return <Checkbox isSelected={value === "on"} isDisabled={held} description={help} onChange={(on) => to(on ? "on" : "off")}>{of.label}</Checkbox>;
  if (of.kind === "switch") return <div><Switch isSelected={value === "on"} isDisabled={held} onChange={(on) => to(on ? "on" : "off")}>{of.label}</Switch>{help && <p className="sh-help">{help}</p>}</div>;
  if (of.kind === "select") return <div className="dg-field"><span aria-hidden="true">{of.label}</span><Select aria-label={of.label} value={value} isDisabled={held} options={(of.choices ?? [{ label: value }]).map((one) => ({ value: one.label, label: one.label }))} onValueChange={to} />{help && <p className="sh-help">{help}</p>}</div>;
  if (of.kind === "choice") return <RadioGroup aria-label={of.label} value={value} isDisabled={held} onChange={to} className="dg-radios"><span className="dg-label" aria-hidden="true">{of.label}</span>{help && <p className="sh-help">{help}</p>}{(of.choices ?? []).map((one) => <Radio key={one.label} value={one.label} description={one.says}>{one.label}</Radio>)}</RadioGroup>;
  if (of.kind === "long text") return <TextArea label={of.label} rows={4} value={value} isDisabled={held} help={help} {...(refused === undefined ? {} : { error: refused })} onChange={to} />;
  // A secret is never drawn back, nor held: the box alone has it.
  if (of.kind === "secret") return <TextField type="password" label={of.label} isDisabled={held} help={[help, "It is not kept if you close this."].filter(Boolean).join(" ")} error={refused} autoComplete="off" />;
  return <TextField label={of.label} value={value} isDisabled={held} help={help} {...(refused === undefined ? {} : { error: refused })} spellCheck={false} onChange={to} />;
}

const LOOK: Record<Answer["kind"], "secondary" | "primary" | "danger" | "grants"> = { leaves: "secondary", "way out": "secondary", plain: "secondary", main: "primary", red: "danger", grant: "grants" };
const START: Record<Shape, boolean> = { "Question, two answers": true, "Destructive, with what is lost": true, "Trust page": true, "It leaves this Mac": true, Form: false, "Steps and sign-ins": false, "Pick from a list": false, "Read only": false };
/** Over the window it holds everything; in its place it is a picture that can be pressed. */
export function Shaped({ of, onDone, place = false, page = false, step = 0, refused = false, busy = false, about = "" }: { /** What the form is for: its words wait there. */ about?: string; of: Modal; onDone: (answer: string, says?: string) => void; place?: boolean; page?: boolean; step?: number; refused?: boolean; busy?: boolean }) {
  const [at, setAt] = useState(step), [works, setWorks] = useState(false), [more, setMore] = useState(false), [told, setTold] = useState(false);
  const [fixed, setFixed] = useState<string[]>([]);
  const keeps = about !== "" && !place && !START[of.shape];
  const [values, setAll] = useState<Record<string, string>>(() => (keeps ? formOf(about) : {}));
  const setValues = (to: Record<string, string>) => { setAll(to); if (keeps) keepForm(about, Object.values(to).some((one) => one.trim() !== "") ? to : null); };
  const read: Face = at > 0 && of.secondStep ? of.secondStep : of;
  const turned = read.turn?.(Object.fromEntries(read.fields.map((one) => [one.label, values[one.label] ?? one.sample])));
  const face: Face = turned ? { ...read, ...turned } : read;
  const inside = useRef<HTMLDivElement>(null);
  const heavy = face.answers.some((one) => one.kind === "red" || one.kind === "grant" || one.kind === "leaves");
  const seen = useEnd(inside, heavy && !page);
  // The other end does its part, and the next step comes by itself.
  useEffect(() => { if (!of.comesNext || at > 0 || place) return undefined; const next = setTimeout(() => setAt(1), 3000); return () => clearTimeout(next); }, [of, at, place]);
  // One way for every form: the button is not lit, and what is missing stands beside it (attack 40).
  const empty = face.fields.find((one) => (one.kind === "text" || one.kind === "long text") && one.required && !(values[one.label] ?? one.sample).trim());
  const missing = empty && (/name/i.test(empty.label) ? "Give it a name." : /^What to/.test(empty.label) ? "Write what to ask." : /answer/i.test(empty.label) ? "Write your answer." : `${empty.label} is empty.`);
  const lacks = missing !== undefined || (face.needsAll && face.fields.some((one) => !(values[one.label] ?? one.sample)));
  const bodyId = useId();
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);
  const held = works || busy;
  const out = face.answers.find((one) => one.kind === "way out"), rest = face.answers.filter((one) => one !== out);
  const main = rest.at(-1), between = rest.slice(0, -1);
  const act = (one: Answer) => {
    if (held || (one === main && lacks) || (!seen && ["red", "grant", "leaves"].includes(one.kind))) return;
    // The same name is no rename: the form goes, and nothing was done.
    if (one === main && /^Rename /.test(face.title) && face.fields.length > 0 && face.fields.every((two) => (values[two.label] ?? two.sample).trim() === two.sample)) return onDone(face.escape);
    const then = () => {
      if (one === main && keeps) keepForm(about, null);
      setWorks(false);
      if (page && at === 1) { setAt(0); if (one === main) { setFixed([...fixed, of.lists.flatMap((list) => list.rows).find((row) => row.says === "Fix")?.text ?? ""]); onDone(one.words, `${face.title} is set`); } return; }
      if (page && one.kind === "plain") return onDone(one.words);
      if (of.secondStep && at === 0 && one === main) setAt(1); else onDone(one.words);
    };
    if (!one.busy) return then();
    setWorks(true);
    timer.current = window.setTimeout(then, SEEN);
  };
  const button = (one: Answer): DialogAction => ({ children: held && one.busy ? one.busy : one.kind === "leaves" ? <span className="sh-up"><Upload aria-hidden="true" />{one.words}</span> : one.words, reserve: one.busy ? [one.words, one.busy] : undefined, variant: LOOK[one.kind], unavailable: held || (one === main && lacks) || (!seen && ["red", "grant", "leaves"].includes(one.kind)), ...(one.kind === "leaves" ? { "data-grants": "", "data-leaves": "" } : {}), "aria-busy": (held && one === main) || undefined, onPress: () => act(one) }) as DialogAction;
  const trust = of.shape === "Trust page", // Doctor's rows are read and mended, not picked.
    pick = of.shape === "Pick from a list" && !of.lists.some((list) => list.rows.some((row) => row.says === "Fix"));
  const named = trust && face.lists.length > 1;
  const first = more ? face.fields : face.fields.slice(0, 5);
  const field = refused && face.fields.find((one) => one.kind === "text" || one.kind === "secret" || one.kind === "long text");
  // Which step it is stands at the foot, in one place for all of them.
  const nth = face.lines.find((one) => /^Step \d+ of \d+$/.test(one)), lines = face.lines.filter((one) => one !== nth);
  const body: ReactNode = (
    <div className="sh-body" id={bodyId} data-shape={of.shape} ref={inside}>
      {face.facts && face.fields.length === 0 && <Allows lists={face.facts.map(([label, text]) => ({ label, rows: [{ text }] }))} />}
      {lines.length > 0 && <div className="sh-lines">{lines.map((one) => <p key={one}>{one}</p>)}</div>}
      {of.details && at === 0 && <div className="sh-told"><Button variant="ghost" size="sm" className="sh-more" icon={<ChevronRight aria-hidden="true" />} aria-expanded={told} onPress={() => setTold(!told)}>{told ? "Less" : "More"}</Button>{told && <p>{of.details}</p>}</div>}
      {first.length > 0 && <div className="dg-form">{first.map((one) => <OneField key={one.label} of={one} held={held} value={values[one.label] ?? one.sample} refused={field === one ? of.refusal : undefined} to={(value) => setValues({ ...values, [one.label]: value })} />)}
        {face.fields.length > 5 && <Button variant="ghost" className="sh-more" icon={<ChevronRight aria-hidden="true" />} aria-expanded={more} onPress={() => setMore(!more)}>{more ? "Fewer choices" : `${face.fields.length - 5} more ${face.fields.length === 6 ? "choice" : "choices"}`}</Button>}</div>}
      {pick ? face.lists.map((list) => <section key={list.label} className="sh-list">{face.lists.length > 1 && <h3 aria-hidden="true">{list.label}</h3>}<List aria-label={list.label} className="sh-pick" onAction={(id) => onDone(String(id))}>{list.rows.map((one) => <ListRow key={one.text} id={one.text} textValue={one.text}><RowLabel>{one.text}</RowLabel>{one.says && <RowTrail>{one.says}</RowTrail>}</ListRow>)}</List></section>)
        : named ? <Allows lists={face.lists} /> : face.lists.map((one) => <Goes key={one.label} {...one} fixed={fixed} fix={page ? (row) => (row === of.lists.flatMap((list) => list.rows).find((two) => two.says === "Fix")?.text && of.secondStep ? setAt(1) : onDone("Fix", "Could not read what would move. Nothing was moved")) : undefined} />)}
      {face.facts && face.fields.length > 0 && <Allows lists={face.facts.map(([label, text]) => ({ label, rows: [{ text }] }))} />}
      {face.after && <div className="sh-lines">{face.after.map((one) => <p key={one}>{one}</p>)}</div>}
      {refused && !field && of.refusal && <p className="sh-refused" role="alert">{of.refusal}</p>}
      {!page && between.length > 1 && <div className="sh-between">{between.slice(0, -1).map((one) => <Button key={one.words} variant={LOOK[one.kind] as "secondary"} onPress={() => act(one)}>{one.words}</Button>)}</div>}
    </div>
  );
  const starts = (dialog: HTMLElement) => face.startsOn.startsWith("the ") ? dialog : [...dialog.querySelectorAll<HTMLElement>("button")].find((one) => one.textContent?.trim() === face.startsOn) ?? dialog.querySelector<HTMLElement>(`[aria-label="${CSS.escape(face.startsOn)}"]`) ?? (face.fields.length > 0 && !START[of.shape] ? dialog.querySelector<HTMLElement>("input, textarea") : null);
  const props = {
    title: face.title, subtitle: face.subtitle, size: pick || of.shape === "Read only" ? "wide" as const : undefined, initialFocus: starts, className: "sh-dialog",
    onClose: () => { if (!held) onDone(face.escape); },
    cancel: out ? { children: out.words, onPress: () => { if (!held) onDone(out.words); } } : false as const,
    alternative: between.length > 0 ? button(between.at(-1)!) : undefined,
    main: main ? { ...button(main), byReturn: main.kind === "main" && face.returnAnswers } as DialogAction : undefined,
    children: body, summary: seen ? missing ?? nth : TO_END, ...(START[of.shape] ? { "aria-describedby": bodyId } : {}),
  };
  // A page that is only read is left by its tab. One that is filled in has its way out beside the main answer.
  if (page) return <div className="sh-page">{at === 1 && <h2>{face.title}</h2>}{body}{rest.length > 0 && <footer>{[...rest].reverse().map((one) => { const { children, variant, onPress } = button(one) as { children: ReactNode; variant: "secondary"; onPress: () => void }; return <Button key={one.words} variant={variant} onPress={onPress}>{children}</Button>; })}{out && out.words !== "Close" && <Button unavailable={held} onPress={() => (at === 1 ? setAt(0) : onDone(out.words))}>{out.words}</Button>}</footer>}</div>;
  const alert = START[of.shape];
  return place ? <DialogInPlace key={at} alert={alert} {...props} /> : alert ? <AlertDialog key={at} {...props} /> : <Dialog key={at} {...props} />;
}

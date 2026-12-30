// PROTOTYPE (#10909), throwaway: never merged. The seven shapes every modal comes from (137), on the app's own dialog, field and
// list. Their words are data (`modals-data.ts`, read from today's app). The rules are those of "The shapes" in modals.md:
// a question and a destructive one start on what loses least, a grant is never found by Return, a refusal stands above the
// answers (a field's own under the field), and a second step is the same dialog with new words.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "../../src/ui/button/Button";
import { AlertDialog, Dialog, DialogInPlace, type DialogAction } from "../../src/ui/dialog/Dialog";
import { TextArea, TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { Checkbox } from "../../src/ui/choice/Checkbox";
import { Radio, RadioGroup } from "../../src/ui/choice/Radio";
import { Switch } from "../../src/ui/choice/Switch";
import { List, ListRow } from "../../src/ui/list/List";
import { RowLabel, RowTrail } from "../../src/ui/list/Row";
import { MODALS, type Answer, type Face, type Field, type Listed, type Modal, type Shape } from "./modals-data";

/** The words were written for one name each; from its real place a modal has the name of what was pressed. */
const NAMED: Record<number, string> = { 14: "lantern", 42: "Make the basket survive a reload", 67: "search-rewrite" };
export const modalOf = (row: number, name?: string): Modal | undefined => {
  const one = MODALS.find((one) => one.row === row);
  return one && name && NAMED[row] ? JSON.parse(JSON.stringify(one).replaceAll(NAMED[row], JSON.stringify(name).slice(1, -1))) : one;
};
/** What a list's box shows before it scrolls. */
const IN_SIGHT = 7;

/** What goes, or what is meant: its name, then its rows. */
export function Goes({ label, rows }: Listed) {
  return (
    <section className="sh-list"><h3>{label}</h3>
      {rows.length > 0 && <ul className="sh-rows" tabIndex={rows.length > IN_SIGHT ? 0 : undefined} aria-label={label}>{rows.map((one) => <li key={one.text}><span>{one.text}</span>{one.says && <small>{one.says}</small>}</li>)}</ul>}
    </section>
  );
}
/** What a yes allows: label and value, whole and never folded away. */
export const Allows = ({ lists }: { lists: Listed[] }) => (
  <dl className="sh-allows">{lists.filter((one) => one.rows.length > 0).map((one) => <div key={one.label}><dt>{one.label}</dt><dd>{one.rows.map((row) => <span key={row.text}>{row.text}{row.says && <small>{row.says}</small>}</span>)}</dd></div>)}</dl>
);

function OneField({ of, value, to, held, refused }: { of: Field; value: string; to: (value: string) => void; held: boolean; refused?: string }) {
  const help = of.help || undefined;
  if (of.kind === "tick") return <Checkbox isSelected={value === "on"} isDisabled={held} description={help} onChange={(on) => to(on ? "on" : "off")}>{of.label}</Checkbox>;
  if (of.kind === "switch") return <div><Switch isSelected={value === "on"} isDisabled={held} onChange={(on) => to(on ? "on" : "off")}>{of.label}</Switch>{help && <p className="sh-help">{help}</p>}</div>;
  if (of.kind === "select") return <div className="dg-field"><span aria-hidden="true">{of.label}</span><Select aria-label={of.label} value={value} isDisabled={held} options={(of.choices ?? [{ label: value }]).map((one) => ({ value: one.label, label: one.label }))} onValueChange={to} />{help && <p className="sh-help">{help}</p>}</div>;
  if (of.kind === "choice") return <RadioGroup aria-label={of.label} value={value} isDisabled={held} onChange={to} className="dg-radios"><span className="dg-label" aria-hidden="true">{of.label}</span>{(of.choices ?? []).map((one) => <Radio key={one.label} value={one.label} description={one.says}>{one.label}</Radio>)}{help && <p className="sh-help">{help}</p>}</RadioGroup>;
  if (of.kind === "long text") return <TextArea label={of.label} rows={4} value={value} isDisabled={held} help={help} error={refused} onChange={to} />;
  // A secret is never drawn back, nor held: the box alone has it.
  if (of.kind === "secret") return <TextField type="password" label={of.label} isDisabled={held} help={help} error={refused} autoComplete="off" />;
  return <TextField label={of.label} value={value} isDisabled={held} help={help} error={refused} spellCheck={false} onChange={to} />;
}

const LOOK: Record<Answer["kind"], "secondary" | "primary" | "danger" | "grants"> = { "way out": "secondary", plain: "secondary", main: "primary", red: "danger", grant: "grants" };
const START: Record<Shape, boolean> = { "Question, two answers": true, "Destructive, with what is lost": true, "Trust page": true, Form: false, "Steps and sign-ins": false, "Pick from a list": false, "Read only": false };
/** Over the window it holds everything; in its place it is a picture that can be pressed. */
export function Shaped({ of, onDone, place = false, page = false, step = 0, refused = false, busy = false }: { of: Modal; onDone: (answer: string) => void; place?: boolean; page?: boolean; step?: number; refused?: boolean; busy?: boolean }) {
  const [at, setAt] = useState(step), [works, setWorks] = useState(false), [more, setMore] = useState(false);
  const face: Face = at > 0 && of.secondStep ? of.secondStep : of;
  const [values, setValues] = useState<Record<string, string>>({});
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);
  const held = works || busy;
  const out = face.answers.find((one) => one.kind === "way out"), rest = face.answers.filter((one) => one !== out);
  const main = rest.at(-1), between = rest.slice(0, -1);
  const act = (one: Answer) => {
    if (held) return;
    const then = () => { setWorks(false); if (of.secondStep && at === 0 && one === main) setAt(1); else onDone(one.words); };
    if (!one.busy) return then();
    setWorks(true);
    timer.current = window.setTimeout(then, 900);
  };
  const button = (one: Answer): DialogAction => ({ children: held && one.busy ? one.busy : one.words, reserve: one.busy ? [one.words, one.busy] : undefined, variant: LOOK[one.kind], unavailable: held, "aria-busy": (held && one === main) || undefined, onPress: () => act(one) }) as DialogAction;
  const trust = of.shape === "Trust page", pick = of.shape === "Pick from a list";
  const named = trust && face.lists.length > 1;
  const first = more ? face.fields : face.fields.slice(0, 5);
  const field = refused && face.fields.find((one) => one.kind === "text" || one.kind === "secret" || one.kind === "long text");
  // Which step it is stands at the foot, in one place for all of them.
  const nth = face.lines.find((one) => /^Step \d+ of \d+$/.test(one)), lines = face.lines.filter((one) => one !== nth);
  const body: ReactNode = (
    <div className="sh-body" data-shape={of.shape}>
      {lines.length > 0 && <div className="sh-lines">{lines.map((one) => <p key={one}>{one}</p>)}</div>}
      {first.length > 0 && <div className="dg-form">{first.map((one) => <OneField key={one.label} of={one} held={held} value={values[one.label] ?? one.sample} refused={field === one ? of.refusal : undefined} to={(value) => setValues({ ...values, [one.label]: value })} />)}
        {face.fields.length > 5 && <Button inline variant="ghost" aria-expanded={more} onPress={() => setMore(!more)}>{more ? "Fewer choices" : `${face.fields.length - 5} more ${face.fields.length === 6 ? "choice" : "choices"}`}</Button>}</div>}
      {pick ? face.lists.map((list) => <section key={list.label} className="sh-list">{face.lists.length > 1 && <h3 aria-hidden="true">{list.label}</h3>}<List aria-label={list.label} className="sh-pick" onAction={(id) => onDone(String(id))}>{list.rows.map((one) => <ListRow key={one.text} id={one.text} textValue={one.text}><RowLabel>{one.text}</RowLabel>{one.says && <RowTrail>{one.says}</RowTrail>}</ListRow>)}</List></section>)
        : named ? <Allows lists={face.lists} /> : face.lists.map((one) => <Goes key={one.label} {...one} />)}
      {refused && !field && of.refusal && <p className="sh-refused" role="alert">{of.refusal}</p>}
      {!page && between.length > 1 && <div className="sh-between">{between.slice(0, -1).map((one) => <Button key={one.words} variant={LOOK[one.kind] as "secondary"} onPress={() => act(one)}>{one.words}</Button>)}</div>}
    </div>
  );
  const starts = (dialog: HTMLElement) => [...dialog.querySelectorAll<HTMLElement>("button")].find((one) => one.textContent?.trim() === face.startsOn) ?? dialog.querySelector<HTMLElement>(`[aria-label="${CSS.escape(face.startsOn)}"]`) ?? (face.fields.length > 0 && !START[of.shape] ? dialog.querySelector<HTMLElement>("input, textarea") : null);
  const props = {
    title: face.title, subtitle: face.subtitle, size: pick || of.shape === "Read only" ? "wide" as const : undefined, initialFocus: starts, className: "sh-dialog",
    onClose: () => { if (!held) onDone(face.escape); },
    cancel: out ? { children: out.words, onPress: () => { if (!held) onDone(out.words); } } : false as const,
    alternative: between.length > 0 ? button(between.at(-1)!) : undefined,
    main: main ? { ...button(main), byReturn: main.kind === "main" && face.returnAnswers } as DialogAction : undefined,
    children: body, summary: nth,
  };
  // A page is left by its tab, so its way out is no button.
  if (page) return <div className="sh-page">{body}{rest.length > 0 && <footer>{[...rest].reverse().map((one) => { const { children, variant, onPress } = button(one) as { children: ReactNode; variant: "secondary"; onPress: () => void }; return <Button key={one.words} variant={variant} onPress={onPress}>{children}</Button>; })}</footer>}</div>;
  const alert = START[of.shape];
  return place ? <DialogInPlace key={at} alert={alert} {...props} /> : alert ? <AlertDialog key={at} {...props} /> : <Dialog key={at} {...props} />;
}

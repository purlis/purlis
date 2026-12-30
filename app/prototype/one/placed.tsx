// PROTOTYPE (#10909), throwaway: never merged. A form of the list of modals that needs no dialog: it stands on the page of the
// thing it changes (BETTER, 142). Its words are the list's own (`modals-data.ts`); it says why its answer is off, and what it did.
import { useId, useState } from "react";
import { Button } from "../../src/ui/button/Button";
import { MODALS } from "./mends";
import { OneField } from "./shapes";

export function Placed({ row, lines = false, more = false, fresh = false, sample, said, done, wrongly }: { /** What is wrong with what was typed. */ wrongly?: (values: Record<string, string>) => string | undefined; /** Makes something new: what it suggests may stand. */ fresh?: boolean; row: number; /** Its lines above the fields. */ lines?: boolean; /** Its third answer too. */ more?: boolean; sample?: Record<string, string>; said: string; done?: (values: Record<string, string>) => void }) {
  const of = MODALS.find((one) => one.row === row)!;
  const main = of.answers.find((one) => one.kind === "main" || one.kind === "grant")!;
  const third = more ? of.answers.find((one) => one.kind === "plain") : undefined;
  const first = Object.fromEntries(of.fields.map((one) => [one.label, sample?.[one.label] ?? one.sample ?? ""]));
  const [kept, setKept] = useState(first);
  const [values, setValues] = useState(first);
  const [at, setAt] = useState<"rest" | "works" | "done" | "copied">("rest");
  const [all, setAll] = useState(false);
  const id = useId();
  const wrong = of.fields.find((one) => one.kind === "number" && values[one.label] !== "" && !/^[1-9]\d*$/.test(values[one.label]));
  const refusal = wrongly?.(values);
  const empty = of.fields.find((one) => one.required && values[one.label].trim() === "");
  const same = of.fields.every((one) => values[one.label] === kept[one.label]);
  const why = refusal ? refusal : wrong ? `${wrong.label} takes a whole number of at least 1.` : empty ? `Fill in ${empty.label} first.` : same && !fresh && at === "rest" ? "Nothing is changed yet." : "";
  const shown = all ? of.fields : of.fields.slice(0, 5);
  const save = () => { setAt("works"); setTimeout(() => { setKept(values); setAt("done"); done?.(values); }, 500); };
  return (
    <div className="pl" data-placed={row}>
      {lines && of.lines.map((one) => <p key={one}>{one}</p>)}
      {shown.map((one) => <OneField key={one.label} of={one} held={at === "works"} value={values[one.label]} refused={wrong === one ? (of.refusal ?? "Type a whole number of at least 1, or leave it empty.") : undefined} to={(value) => { setAt("rest"); setValues({ ...values, [one.label]: value }); }} />)}
      {!all && of.fields.length > 5 && <button type="button" className="w-more-says" onClick={() => setAll(true)}>{of.fields.length - 5} more, each with a default</button>}
      <div className="pl-acts">
        <Button variant={main.kind === "grant" ? "grants" : "secondary"} pending={at === "works"} pendingSays={main.busy?.replace("…", "") ?? "Saving"} unavailable={at !== "works" && (why !== "" || (same && !fresh))} aria-describedby={id} onPress={save}>{main.words}</Button>
        {third && <Button variant="ghost" onPress={() => setAt("copied")}>{third.words}</Button>}
      </div>
      <p id={id} role="status">{at === "done" && same ? said : at === "copied" ? "The request is on the clipboard. Send it to an owner." : why || "\u00a0"}</p>
    </div>
  );
}

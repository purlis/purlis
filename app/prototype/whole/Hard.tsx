// PROTOTYPE (#10909), throwaway: never merged. Files that are hard to read: one line says what each is, and what there is to see is seen.
import { Button } from "../../src/ui/button/Button";
import { get } from "./store";
import { finOf, putFin, type Changed } from "./finished";

/** What it is, in one line, and the person's own word for it: it counts as not read until its lines were in sight or it was said to be fine. */
export function HardLine({ id, one, open }: { id: string; one: Changed; open: () => void }) {
  const fine = finOf(get(), id).fine ?? [], is = fine.includes(one.file);
  return (
    <p className="fw-hard"><span>{is ? `${one.hard!.says} You said it is fine.` : one.hard!.says}</span>
      {one.hard!.is === "none" && <Button size="sm" aria-label={`Open ${one.file} in its app`} onPress={open}>Open in its app</Button>}
      <Button size="sm" variant="ghost" aria-label={`${is ? "Take back that it is fine" : "It is fine"}: ${one.file}`} onPress={() => putFin(id, { fine: is ? fine.filter((two) => two !== one.file) : [...fine, one.file] })}>{is ? "Take back" : "It is fine"}</Button></p>
  );
}
const Basket = ({ round }: { round: boolean }) => (
  <svg viewBox="0 0 96 72" aria-hidden="true"><path d={round ? "M14 28h68l-8 30a6 6 0 0 1-6 4H28a6 6 0 0 1-6-4z" : "M14 28h68l-10 34H24z"} /><path d={round ? "M30 28a18 18 0 0 1 36 0" : "M30 28 42 10M66 28 54 10"} />{round && <circle cx="74" cy="20" r="9" data-dot="" />}</svg>
);
/** A picture stands before and after, side by side and at one size. */
export const Pictures = ({ file }: { file: string }) => (
  <div className="fw-pics" data-read-part={file} data-read-key={file}>
    <figure><Basket round={false} /><figcaption>Before, 96 × 72</figcaption></figure>
    <figure><Basket round /><figcaption>After, 96 × 72</figcaption></figure>
  </div>
);
/** A table is a table: what changed is marked in its cells, and the old value stands beside the new one. */
export const Table = ({ file, rows }: { file: string; rows: string[][] }) => (
  <div className="fw-table" data-read-part={file} data-read-key={file}>
    <table><thead><tr>{rows[0].map((one) => <th key={one} scope="col">{one}</th>)}</tr></thead>
      <tbody>{rows.slice(1).map((row) => <tr key={row[0]} data-is={row[0].startsWith("+") ? "new" : undefined}>{row.map((cell, n) => { const [old, now] = cell.replace(/^\+/, "").split(">"); return <td key={n} data-is={now ? "new" : undefined}>{now ? <><del>{old}</del> <ins>{now}</ins></> : old}</td>; })}</tr>)}</tbody></table>
  </div>
);

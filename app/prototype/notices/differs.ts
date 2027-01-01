// PROTOTYPE (#10909), throwaway: never merged. What is new in an ask since a person had it open (59.1). No page and no queue in here: two asks in,
// the new words out.
import type { Ask } from "./cards";

/** One text: its new part, whole words, between what both have at the start and at the end. */
function part(was: string, now: string): string | undefined {
  if (was === now) return undefined;
  const a = was.split(/(\s+)/), b = now.split(/(\s+)/);
  let start = 0, end = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  while (end < a.length - start && end < b.length - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end += 1;
  const fresh = b.slice(start, b.length - end).join("").trim(), gone = a.slice(start, a.length - end).join("").trim();
  return fresh || `without “${gone}”`;
}
const text = (ask: Ask): (string | undefined)[] => [ask.command, ask.words, ask.q, ask.short, ask.heavy, ask.quote, ask.where, ask.commit, ask.yes?.says];
const rows = (ask: Ask): string[] => [
  ...(ask.choices ?? []), ...(ask.notes ?? []), ...(ask.brief ?? []), ...(ask.facts ?? []).map((one) => one.says), ...(ask.rules ?? []).map((one) => one.join(": ")), ...(ask.details ?? []).map((one) => one.join(": ")),
  ...[...(ask.files ?? []), ...(ask.others ?? [])].flatMap((one) => [one.path, ...one.lines.map((line) => line.replace(/^[+-] ?/, ""))]),
];
/** The new parts, each once; empty when it says what it said. */
export function newIn(was: Ask, now: Ask): string[] {
  const a = text(was), b = text(now), old = new Set(rows(was)), all: string[] = [];
  b.forEach((one, at) => { const is = part(a[at] ?? "", one ?? ""); if (is) all.push(is); });
  const fresh = rows(now).filter((one) => one.trim() && !old.has(one)), have = new Set(rows(now));
  all.push(...fresh);
  if (fresh.length === 0) all.push(...[...old].filter((one) => one.trim() && !have.has(one)).map((one) => `without “${one}”`));
  const plain = [...new Set(all.map((one) => one.replaceAll("`", "")))];
  return plain.filter((one) => !plain.some((two) => two !== one && two.includes(one)));
}

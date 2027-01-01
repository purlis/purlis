// PROTOTYPE (#10909), throwaway: never merged. An ask whose words changed after it was open says so until it is answered, everywhere it stands (59.1):
// one line names the new words, and they are marked where they stand.
import { useEffect, useLayoutEffect, type RefObject } from "react";
import { metWith, useQ, type Ask } from "./queue";
import { inWindow } from "./sight";

export const CHANGED = "Changed since you opened it";
/** All marks of the window in one: each card brings its own ranges and takes them away again. */
const marks = typeof Highlight === "undefined" ? undefined : new Highlight();
if (marks) CSS.highlights.set("changed", marks);
function rangesOf(box: HTMLElement, words: readonly string[]): Range[] {
  const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT), nodes: { node: Text; at: number }[] = [];
  let all = "";
  for (let one = walk.nextNode() as Text | null; one; one = walk.nextNode() as Text | null) {
    if (one.parentElement?.closest(".n-changed, button, .sr-only")) continue;
    nodes.push({ node: one, at: all.length });
    all += one.data;
  }
  const put = (range: Range, at: number, end: boolean) => {
    const on = [...nodes].reverse().find((one) => (end ? one.at < at : one.at <= at))!;
    range[end ? "setEnd" : "setStart"](on.node, Math.min(on.node.length, at - on.at));
  };
  return words.flatMap((one) => {
    const out: Range[] = [];
    for (let at = all.indexOf(one); at >= 0; at = all.indexOf(one, at + one.length)) {
      const range = document.createRange();
      put(range, at, false); put(range, at + one.length, true);
      out.push(range);
    }
    return out;
  });
}
export function Changed({ ask, box }: { ask: Ask; box: RefObject<HTMLElement | null> }) {
  const fresh = useQ().changed[ask.id];
  // Open and in sight for a moment: from here on a person may know its words.
  useEffect(() => {
    const timer = setInterval(() => {
      const on = box.current?.getBoundingClientRect();
      if (inWindow() && on && on.height > 0 && on.bottom > 0 && on.top < innerHeight) { metWith(ask); clearInterval(timer); }
    }, 300);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ask.id]);
  useLayoutEffect(() => {
    if (!marks || !fresh || !box.current) return undefined;
    const all = rangesOf(box.current, fresh);
    all.forEach((one) => marks.add(one));
    return () => all.forEach((one) => marks.delete(one));
  });
  if (!fresh) return null;
  const first = fresh[0].length > 90 ? `${fresh[0].slice(0, 90)}…` : fresh[0];
  return <p className="n-changed" data-heard="">{CHANGED}: <b>{first}</b>{fresh.length > 1 && `, and ${fresh.length - 1} more`}</p>;
}

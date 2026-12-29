// PROTOTYPE (#10907), throwaway: never merged. Two ways to be short: a name cut in its middle, and
// a chat's words cut at the end of their first line.
import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { Tooltip } from "../../src/ui/tooltip/Tooltip";

function useWide(on: RefObject<HTMLElement | null>, look: (el: HTMLElement) => void, ...of: unknown[]) {
  useLayoutEffect(() => {
    const el = on.current!;
    const now = () => look(el);
    now();
    const seen = new ResizeObserver(now);
    seen.observe(el);
    return () => seen.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, of);
}
const pen = document.createElement("canvas").getContext("2d")!;
/** Its start and its ending stay: what kind of file it is, and which one. */
export const inMiddle = (text: string, room: number) => {
  if (text.length <= room) return text;
  const end = Math.max(8, Math.floor((room - 1) / 2));
  return `${text.slice(0, Math.max(3, room - 1 - end))}…${text.slice(-end)}`;
};
/** A file's name in one row. The whole of it is in the tooltip, and pressing it shows its lines. */
export function FileName({ path, says = path, press }: { path: string; /** The part to draw. */ says?: string; press?: () => void }) {
  const box = useRef<HTMLSpanElement>(null);
  const [room, setRoom] = useState(999);
  useWide(box, (el) => {
    pen.font = getComputedStyle(el).font;
    setRoom(Math.floor(el.clientWidth / pen.measureText("0").width));
  }, says);
  const cut = inMiddle(says, room);
  const drawn = <span ref={box} className="n-name-in">{cut}</span>;
  if (!press) return <code className="n-name" aria-label={path}>{drawn}</code>;
  const name = <button type="button" tabIndex={-1} className="n-name" aria-label={`${path}: show its lines`} onClick={press}>{drawn}</button>;
  return cut === path ? name : <Tooltip tip={path}>{name}</Tooltip>;
}
/** The chat's words, marked as its own: the first line, and the rest behind Show. */
export function Words({ text, label }: { text: string; label: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const [whole, setWhole] = useState(false);
  const [cut, setCut] = useState(false);
  useWide(box, (el) => { if (!whole) setCut(el.scrollWidth > el.clientWidth + 1); }, text, whole);
  return (
    <p className="n-words-of" data-whole={whole || undefined}>
      <span className="n-label">{label}</span><span ref={box}>“{text}”</span>
      {(cut || whole) && <button type="button" className="n-link" aria-expanded={whole} onClick={() => setWhole(!whole)}>{whole ? "Fold" : "Show"}</button>}
    </p>
  );
}

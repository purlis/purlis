// PROTOTYPE (#10909), throwaway: never merged. Text: one size, for the whole window. Bars, rows and icons grow with it,
// and what no longer fits goes where it goes in a narrow window.
import { useSyncExternalStore } from "react";
import { Button } from "../../../src/ui/button/Button";
import { Select } from "../../../src/ui/select/Select";
import { Row } from "./rows";
import type { Page2 } from "./pages";

const SIZES = [10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24], USUAL = 13;
const asked = Number(new URLSearchParams(location.search).get("text"));
let size = SIZES.includes(asked) ? asked : USUAL;
const heard = new Set<() => void>();
export const textSize = () => size;
export function setText(to: number) {
  size = to;
  parent.postMessage({ text: to }, "*");
  heard.forEach((one) => one());
}
/** One step up or down, by a key or from Command K. */
export const stepText = (by: 1 | -1) => setText(SIZES[Math.min(SIZES.length - 1, Math.max(0, SIZES.indexOf(size) + by))]);
export const usualText = () => setText(USUAL);
const useText = () => useSyncExternalStore((one) => { heard.add(one); return () => heard.delete(one); }, textSize);

function Size() {
  const is = useText();
  return (
    <Row id="text-size" name="Text size" help="For the whole window: words, rows, icons and terminals.">
      <div className="r2-pair">
        {is !== USUAL && <Button size="sm" variant="ghost" onPress={usualText}>{`Back to ${USUAL}`}</Button>}
        <Select aria-label="Text size" value={String(is)} onValueChange={(to: string) => setText(Number(to))} options={SIZES.map((one) => ({ value: String(one), label: one === USUAL ? `${one}, as it comes` : String(one) }))} />
      </div>
    </Row>
  );
}
export const TEXT_PAGE: Page2 = { id: "you.text", label: "Text", level: "you", sheets: () => [{ title: "Text", bare: true, rows: [{ id: "text-size", words: "text size font larger smaller zoom terminal letters", set: () => size !== USUAL, draw: () => <Size /> }] }] };

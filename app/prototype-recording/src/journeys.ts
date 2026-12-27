// PROTOTYPE for #10723. The journeys that are recorded.
import { log, wait } from "./drive";
import { write } from "./core";
import { MARK } from "./markers";
import { change, plant } from "./plant";

export const journeys: Record<string, () => Promise<void>> = {
  /** Every place a string can be: planted while it records, then changed in place. `app.tsx`
   *  plants once before the recorder starts too, so the first snapshot holds them all. */
  async markers() {
    const box = plant();
    await wait(400);
    change(box);
    await wait(300);
    for (let n = 1; n < 7; n++) write(n, `${MARK.terminal} line ${n}\r\n`);
    const keys = document.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea");
    if (keys !== null) {
      keys.value = MARK.typed;
      keys.dispatchEvent(new InputEvent("input", { bubbles: true, data: MARK.typed }));
    }
    await wait(500);
    log.push("planted");
  },
};

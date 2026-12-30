// PROTOTYPE (#10909), throwaway: never merged. `?sheet=working`: the sign for working in its three
// ways, beside every other state, at 16 and 20 px, in words and in a button.
import { Mark } from "../calm/parts";
import type { State } from "../calm/Shape";
import { Working } from "../calm/Working";
import { Button } from "../../src/ui/button/Button";
import { useLook } from "./ui";

const WAYS = [["ring", "A an open ring that turns"], ["light", "B a light round the square's edge"], ["line", "C a line that fills under the square"]] as const;
const ROWS: [State | "working-news", string, string][] = [
  ["working", "builder", "Working"], ["working", "devops", "Working"], ["idle", "devops", "Idle: no mark"], ["waiting", "analyst", "Waiting on another chat"],
  ["hibernated", "writer", "Hibernated"], ["ended", "steward", "Finished"], ["failed", "builder", "Failed"], ["stuck", "reviewer", "Stuck"], ["needs", "accessibility-specialist", "Needs you"], ["cant-tell", "devops", "Can't tell"],
];
/** On trial, in the corner: paused, two bars. The app has no such state today. */
const Paused = ({ who }: { who: string }) => {
  const { theme } = useLook();
  return (
    <span className="w-trial"><Mark who={who} state="waiting" theme={theme} />
      <svg viewBox="0 0 13 13" data-says="paused"><path d="M3.2 1.8h2.3v9.4H3.2zM7.5 1.8h2.3v9.4H7.5z" fill="currentColor" /></svg>
    </span>
  );
};
export function WorkingSheet() {
  const { theme } = useLook();
  return (
    <div className="w-sheet"><div className="w-working" role="main">
      {WAYS.map(([way, says]) => (
        <section key={way} className="w-window" data-work={way} data-icons="16" data-new="c" data-pitch="36" data-marks="out" data-two="" data-frame="shared">
          <h2>{says}</h2>
          <div data-scope="tree" data-part="body">
            {ROWS.map(([state, who, words], at) => (
              <div key={at} className="w-line-of" data-scope="tree" data-part="root"><Mark who={who} state={state as State} theme={theme} /><span>{words}</span></div>
            ))}
            <div className="w-line-of" data-scope="tree" data-part="root"><Paused who="writer" /><span>Paused, on trial</span></div>
          </div>
          <div className="w-line-of"><Mark who="builder" state="working" theme={theme} /><span>In a tab</span></div>
          <div className="w-line-of w-sheet-turns"><Mark who="builder" state="working" theme={theme} /><span>In the front pane's head</span></div>
          <div className="w-line-of w-sheet-turns"><Working alone /><span>Running npm test</span></div>
          <div className="w-line-of"><Button pending pendingSays="Saving…" onPress={() => undefined}>Save again</Button></div>
        </section>
      ))}
    </div></div>
  );
}

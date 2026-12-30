// PROTOTYPE (#10909), throwaway: never merged. A chat that cannot take your words: the cases and what each says. The rule and
// the words are the other prototype's (`panes/world.ts`, 2606). `screen`: the app has a last screen to show. It has none for a chat
// that comes back after a launch, nor for one whose runner is gone; there the line stands top left, with nothing above it.
import type { State } from "../calm/Shape";

export type How = "restoring" | "slow" | "not-back" | "link" | "link-long" | "ended" | "failed" | "hibernated" | "waking" | "resuming" | "host-idle" | "host-turn" | "gone" | "key" | "moving" | "broke";
export type Act = { says: string; to: "back" | "clear" | "try" | "pool" | "new" | "show" };
export type Case = {
  /** Its name in the Try menu. */
  bench: string;
  state: State;
  /** The head's second line: the state in a few words. */
  head: string;
  /** What happened, then what became of the work. */
  says: string; then: string;
  /** The one next step, and at most one quiet one. None: purlis does it by itself, and the words stand plain. */
  acts: Act[];
  /** A lost turn, a lost conversation or a changed key: the only ones with the warning's sign. */
  grave?: boolean;
  screen: boolean;
};
const CLEAR: Act = { says: "Clear pane", to: "clear" };
export const CASES: Record<How, Case> = {
  restoring: { bench: "Came back, no screen", state: "working", head: "Coming back", says: "Starting this chat again", then: "On the same conversation. Nothing was lost.", acts: [], screen: false },
  slow: { bench: "Came back, slow", state: "working", head: "Coming back, slowly", says: "Still starting this chat", then: "It is slower than usual. Nothing was lost.", acts: [{ says: "Start it again", to: "back" }], screen: false },
  "not-back": { bench: "Did not come back", state: "stuck", head: "Did not start", says: "This chat did not start: its folder is not there", then: "Its conversation is kept. purlis tries again at the next launch.", acts: [{ says: "Try again", to: "back" }, CLEAR], screen: false },
  link: { bench: "Connecting again", state: "cant-tell", head: "Connecting again", says: "The link to build-box is down", then: "The chat goes on there. What it wrote comes when the link is back.", acts: [], screen: true },
  "link-long": { bench: "Still connecting", state: "cant-tell", head: "Connecting again, for 6 min", says: "build-box has not answered for 6 minutes", then: "The chat goes on there. purlis tries again every 30 seconds.", acts: [{ says: "Try now", to: "try" }, { says: "Open Pools settings", to: "pool" }], screen: true },
  ended: { bench: "Ended, screen kept", state: "ended", head: "Ended 12 min ago", says: "This chat ended", then: "Its conversation is kept, and Resume goes on with it.", acts: [{ says: "Resume", to: "back" }, CLEAR], screen: true },
  failed: { bench: "Ended without a report", state: "failed", head: "Ended without a report", says: "This task ended without a report", then: "Its branch and its conversation are kept.", acts: [{ says: "Reopen", to: "back" }, CLEAR], screen: true },
  hibernated: { bench: "Hibernated", state: "hibernated", head: "Hibernated 40 min ago", says: "This chat is hibernated", then: "Its conversation is kept. Typing wakes it too.", acts: [{ says: "Wake", to: "back" }], screen: true },
  waking: { bench: "Waking", state: "working", head: "Waking", says: "Waking this chat", then: "On the same conversation.", acts: [], screen: true },
  resuming: { bench: "Resuming", state: "working", head: "Resuming", says: "Resuming this chat", then: "On the same conversation.", acts: [], screen: true },
  "host-idle": { bench: "Host gone, was idle", state: "ended", head: "Stopped", says: "This chat's session host stopped", then: "It was waiting for you, so nothing was lost.", acts: [{ says: "Resume", to: "back" }, CLEAR], screen: true },
  "host-turn": { bench: "Host gone, mid-turn", state: "failed", head: "Stopped in its turn", says: "This chat's session host stopped", then: "The turn it was in is lost. All before it is kept.", acts: [{ says: "Resume", to: "back" }, CLEAR], grave: true, screen: true },
  gone: { bench: "Runner gone", state: "failed", head: "Its runner is gone", says: "build-box was removed, with this chat's conversation", then: "What it pushed is safe, and so are commits that had come back to this Mac. Anything newer is gone.", acts: [{ says: "Start a new chat", to: "new" }, CLEAR], grave: true, screen: false },
  key: { bench: "Key changed", state: "stuck", head: "Not connected", says: "build-box answered with another key than before", then: "It may have been set up anew, or something else answers in its place. Nothing was sent. If you set it up anew, remove its pool and add it again.", acts: [{ says: "Open Pools settings", to: "pool" }], grave: true, screen: true },
  moving: { bench: "Moving", state: "working", head: "Moving to build-box", says: "Moving this chat to build-box", then: "It goes on there, on the same conversation.", acts: [], screen: true },
  broke: { bench: "Pane broke", state: "working", head: "Working", says: "purlis could not draw this pane", then: "The chat in it goes on.", acts: [{ says: "Show it again", to: "show" }], screen: false },
};

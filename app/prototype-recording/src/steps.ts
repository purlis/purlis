// PROTOTYPE for #10723. The other design: a closed list of steps in place of a recording.
/**
 * Listens to the window and writes fixed sentences: what opened, what was pressed, whether it did
 * anything, and a coarse gap. It holds only names out of `names`, purlis's own words, and never
 * reads any other text: a control whose name is not one of them is "a button with no fixed name".
 */
export type Step = { gap: string; said: string };

const GAPS: [number, string][] = [
  [2_000, "at once"],
  [10_000, "after a few seconds"],
  [60_000, "after under a minute"],
  [Infinity, "after over a minute"],
];
const CONTROL =
  "button,a,input,textarea,select,[role=button],[role=tab],[role=option],[role=radio],[role=menuitem],[role=switch],[role=checkbox]";

export function steps(names: (el: Element) => string | undefined) {
  const list: Step[] = [];
  let last = performance.now();
  const say = (said: string) => {
    const now = performance.now();
    const gap = GAPS.find(([most]) => now - last < most)?.[1] ?? "";
    last = now;
    list.push({ gap, said });
  };

  const kind = (el: Element) => {
    const role = el.getAttribute("role") ?? el.tagName.toLowerCase();
    return { input: "field", textarea: "field", a: "link" }[role] ?? role;
  };
  const called = (el: Element) => {
    const name = names(el);
    return name === undefined ? `a ${kind(el)} with no fixed name` : `“${name}”`;
  };

  /** Screens and dialogs, by their heading, as they come and go. */
  let shown = new Map<Element, string>();
  let changes = 0;
  let refusals = 0;
  const REFUSED = "[role=alert],[data-tone=danger],[data-tone=error],.came-back";
  let refusing = new Set<Element>();
  const look = () => {
    const now = new Map<Element, string>();
    const SCREENS =
      "h1,[role=dialog] h2,[role=alertdialog] h2,[role=region][aria-label=Settings],section[aria-label=Settings]";
    for (const el of document.querySelectorAll(SCREENS)) {
      if (el.closest("[hidden],[inert]") !== null) continue;
      now.set(el, names(el) ?? "a screen with no fixed name");
    }
    const before = [...shown.values()];
    const after = [...now.values()];
    shown = now;
    for (const one of after) if (!before.includes(one)) say(`Opened “${one}”`);
    for (const one of before) if (!after.includes(one)) say(`Left “${one}”`);
    const said = new Set(
      [...document.querySelectorAll(REFUSED)].filter((el) => (el.textContent ?? "") !== ""),
    );
    if ([...said].some((el) => !refusing.has(el))) refusals += 1;
    refusing = said;
  };
  const watching = new MutationObserver((records) => {
    changes += records.length;
    look();
  });

  const pressed = (event: Event) => {
    const target = event.target instanceof Element ? event.target : null;
    const el = target?.closest(CONTROL) ?? null;
    if (el === null || el.closest(".xterm") !== null) return;
    const off = el.hasAttribute("disabled") || el.getAttribute("aria-disabled") === "true";
    const at = list.length;
    say(`Pressed ${called(el)}`);
    const [from, refused] = [changes, refusals];
    if (off) list[at].said += ", which was off";
    setTimeout(() => {
      // Read off the page, so a guess: a real build has the core's own answer. A press that left
      // its screen went through, whatever the next screen shows in red.
      const left = list.slice(at + 1).some((one) => one.said.startsWith("Left"));
      if (refusals > refused && !left) list[at].said += ", it was refused";
      else if (!off && changes === from) list[at].said += ", nothing changed";
    }, 600);
  };
  let typing: Element | undefined;
  const typed = (event: Event) => {
    const el = event.target instanceof Element ? event.target : undefined;
    if (el === undefined || el === typing || el.matches("[type=radio],[type=checkbox]")) return;
    typing = el;
    say(el.closest(".xterm") === null ? `Typed in ${called(el)}` : "Typed in a terminal");
  };

  // `pointerdown`, not `click`: a control that is off sends no click.
  document.addEventListener("pointerdown", pressed, true);
  document.addEventListener("input", typed, true);
  watching.observe(document, { childList: true, subtree: true, attributes: true, characterData: true });
  look();
  return {
    list,
    stop: () => {
      watching.disconnect();
      document.removeEventListener("pointerdown", pressed, true);
      document.removeEventListener("input", typed, true);
    },
  };
}

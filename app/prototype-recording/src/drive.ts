// PROTOTYPE for #10723. A person's hand, near enough: the pointer moves, stops, presses.
export const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
export const log: string[] = [];
let at = { x: 720, y: 450 };

function fire(el: Element, kind: string) {
  const init = {
    bubbles: true,
    cancelable: true,
    composed: true,
    clientX: at.x,
    clientY: at.y,
    button: 0,
    buttons: kind.endsWith("down") ? 1 : 0,
    detail: 1,
    ...(JSDOM ? {} : { view: window }),
  };
  el.dispatchEvent(
    kind.startsWith("pointer")
      ? new PointerEvent(kind, { ...init, pointerId: 1, pointerType: "mouse", isPrimary: true })
      : new MouseEvent(kind, init),
  );
}

export async function moveTo(x: number, y: number, ms = 350) {
  const from = at;
  const steps = Math.max(1, Math.round(ms / 25));
  for (let n = 1; n <= steps; n++) {
    at = { x: from.x + ((x - from.x) * n) / steps, y: from.y + ((y - from.y) * n) / steps };
    const over = document.elementFromPoint(at.x, at.y) ?? document.body;
    fire(over, "pointermove");
    fire(over, "mousemove");
    await wait(25);
  }
}

/** jsdom lays nothing out: every element is taken as seen, and nothing is found by a point. */
const JSDOM = navigator.userAgent.includes("jsdom");
if (JSDOM) document.elementFromPoint = () => null;

const seen = (el: Element) => {
  if (JSDOM) return el.closest("[hidden],[inert]") === null;
  const box = el.getBoundingClientRect();
  return box.width > 0 && box.height > 0;
};
const PRESSED =
  "button,[role=button],[role=tab],[role=menuitem],[role=option],[role=radio],a,label,input,[role=link],[role=row],[role=treeitem]";
const says = (el: Element) =>
  [el.getAttribute("aria-label"), (el.textContent ?? "").trim(), el.getAttribute("title")].map(
    (one) => one ?? "",
  );

export function find(what: string | RegExp, among = PRESSED): HTMLElement | undefined {
  return [...document.querySelectorAll<HTMLElement>(among)]
    .filter(seen)
    .find((el) => says(el).some((one) => (typeof what === "string" ? one === what : what.test(one))));
}

export async function press(what: string | RegExp | HTMLElement, think = 500): Promise<boolean> {
  let el = what instanceof HTMLElement ? what : undefined;
  for (let n = 0; el === undefined && n < 30; n++) {
    el = find(what as string | RegExp);
    if (el === undefined) await wait(100);
  }
  if (el === undefined) {
    log.push(`NOT FOUND ${String(what)}`);
    return false;
  }
  el.scrollIntoView({ block: "nearest" });
  const box = el.getBoundingClientRect();
  await moveTo(box.left + box.width / 2, box.top + box.height / 2);
  await wait(think);
  const target = document.elementFromPoint(at.x, at.y) ?? el;
  fire(target, "pointerdown");
  fire(target, "mousedown");
  target.closest<HTMLElement>("button,input,textarea,a,[tabindex]")?.focus();
  await wait(40);
  fire(target, "pointerup");
  fire(target, "mouseup");
  fire(target, "click");
  log.push(`pressed ${says(el).find((one) => one !== "")?.slice(0, 60) ?? "?"}`);
  await wait(600);
  return true;
}

export async function type(el: HTMLInputElement | HTMLTextAreaElement, text: string) {
  const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value")?.set;
  for (let n = 1; n <= text.length; n++) {
    set?.call(el, text.slice(0, n));
    el.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await wait(60);
  }
  log.push("typed");
}

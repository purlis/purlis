// PROTOTYPE for #10723. The arms: what each records, and how it is told to hide.
import { hider, LEFT_OUT, type Vocab } from "./hide";

export type Arm = "off" | "default" | "builtin" | "posthog-default" | "posthog" | "ours";
export type Recording = { raw: any[]; hidden: any[]; stop: () => void; hideMs: () => number };

const read = async (path: string) => (await fetch(path)).json();

export async function vocab(): Promise<Vocab> {
  const [made, labels] = await Promise.all([read("/vocab.json"), read("/labels.json")]);
  return {
    classes: new Set(made.classes),
    attrs: new Set(made.attrs),
    vars: new Set(made.vars),
    icons: new Set(),
    labels: labels.length,
  };
}

const stars = (text: string) => text.replace(/\S/g, "*");
/** Everything each library's own options can hide, turned on. */
const STRICT = {
  maskAllInputs: true,
  maskTextSelector: "*",
  maskTextFn: stars,
  maskInputFn: stars,
  blockSelector: LEFT_OUT,
  slimDOMOptions: "all",
  inlineStylesheet: false,
  inlineImages: false,
  recordCanvas: false,
  collectFonts: false,
};
const SAMPLING = { mousemove: 50, scroll: 150, input: "last" };
const copy = (event: unknown) => JSON.parse(JSON.stringify(event));

export async function start(arm: Arm, keepRaw = true): Promise<Recording> {
  const raw: any[] = [];
  const hidden: any[] = [];
  let spent = 0;
  if (arm === "off") return { raw, hidden, stop: () => {}, hideMs: () => 0 };
  let record: any;
  if (arm.startsWith("posthog")) {
    await import("posthog-js/dist/posthog-recorder.js" as string);
    record = (window as any).__PosthogExtensions__.rrweb.record;
  } else {
    record = (await import("@rrweb/record")).record;
  }
  if (arm === "ours") {
    const hide = hider(await vocab());
    const stop = record({
      ...STRICT,
      sampling: SAMPLING,
      emit: (event: any) => {
        if (keepRaw) raw.push(copy(event));
        const from = performance.now();
        const said = hide(event);
        if (said !== undefined) hidden.push(said);
        spent += performance.now() - from;
      },
    });
    return { raw, hidden, stop, hideMs: () => spent };
  }
  const byName = (name: string, value: string) =>
    name === "class" || name === "style" ? value : stars(value);
  const options = {
    default: {},
    builtin: STRICT,
    "posthog-default": { maskAllInputs: true },
    posthog: { ...STRICT, maskAttributeFn: byName },
  }[arm];
  const stop = record({
    ...options,
    sampling: SAMPLING,
    emit: (event: any) => raw.push(copy(event)),
  });
  return { raw, hidden, stop, hideMs: () => 0 };
}

export const save = (name: string, what: unknown) =>
  fetch(`/save?name=${name}`, { method: "POST", body: JSON.stringify(what) });

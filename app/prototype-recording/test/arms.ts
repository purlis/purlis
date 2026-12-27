// PROTOTYPE for #10723. Each recorder and setting, for the tests in jsdom.
import { readFileSync } from "node:fs";
import { hider, LEFT_OUT, type Vocab } from "../src/hide";

const dist = (name: string) =>
  JSON.parse(readFileSync(`${process.cwd()}/prototype-recording/dist/${name}`, "utf8"));

export const labels: { id: number; text: string; tag: string; file: string }[] =
  dist("labels.json");

/** The words of buttons, headings and the like: the "exact fixed strings" list. */
export const strings = new Set(
  labels
    .filter((one) => /^(\w*Button|h[1-6]|label|legend|Tab|MenuItem|Radio|a|Link)$/.test(one.tag))
    .map((one) => one.text)
    .filter((one) => one.length <= 40),
);

export function vocab(exact = false): Vocab {
  const made = dist("vocab.json");
  return {
    classes: new Set(made.classes),
    attrs: new Set(made.attrs),
    vars: new Set(made.vars),
    icons: new Set(),
    labels: labels.length,
    ...(exact ? { strings } : {}),
  };
}

const stars = (text: string) => text.replace(/\S/g, "*");
export const STRICT = {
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

export const ARMS = [
  "rrweb-default",
  "rrweb-strict",
  "posthog-default",
  "posthog-strict",
  "ours-ids",
  "ours-exact",
] as const;
export type Arm = (typeof ARMS)[number];

export async function record(arm: Arm): Promise<{ events: any[]; stop: () => void }> {
  const events: any[] = [];
  const keep = (event: any) => events.push(JSON.parse(JSON.stringify(event)));
  let start: any;
  if (arm.startsWith("posthog")) {
    await import("posthog-js/dist/posthog-recorder.js" as string);
    start = (window as any).__PosthogExtensions__.rrweb.record;
  } else {
    start = (await import("@rrweb/record")).record;
  }
  if (arm.startsWith("ours")) {
    const hide = hider(vocab(arm === "ours-exact"));
    const emit = (event: any) => {
      const said = hide(event);
      if (said !== undefined) keep(said);
    };
    // An exact word has to pass the recorder's own mask too, or the rule only ever sees stars.
    const maskTextFn = (text: string) =>
      arm === "ours-exact" && strings.has(text.trim()) ? text : stars(text);
    return { events, stop: start({ ...STRICT, maskTextFn, emit }) };
  }
  const options = {
    "rrweb-default": {},
    "rrweb-strict": STRICT,
    "posthog-default": { maskAllInputs: true },
    "posthog-strict": {
      ...STRICT,
      maskAttributeFn: (name: string, value: string) =>
        name === "class" || name === "style" ? value : stars(value),
    },
  }[arm as string];
  return { events, stop: start({ ...options, emit: keep }) };
}

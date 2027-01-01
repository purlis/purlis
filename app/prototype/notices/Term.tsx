// PROTOTYPE (#10907), throwaway: never merged. A pane's terminal: the real xterm, with written pages
// a program could have drawn. It takes typing and echoes it; nothing is run.
import { clock, putFin } from "../whole/finished";
import { branchOf } from "../whole/data";
import { openPage } from "../whole/pages";
import { useLayoutEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import "@xterm/xterm/css/xterm.css";
import { terminalFont, xtermLook, xtermTheme, type Theme } from "../../src/theme/theme";
import { ours } from "./place";
import { plain } from "./raw";
import { askedIn, listen, q, typed } from "./queue";
import { screenFor } from "../whole/data";
import { frontOf, get, set, wsOf } from "../whole/store";
import { lines, sent, shown, tell, told } from "./told";

/** Each pane's terminal by its chat, for what the floating line has to know of it. */
export const terms = new Map<string, Terminal>();
/** What finds in each. */
export const finders = new Map<string, SearchAddon>();
/** ⌘F: the app's find bar over the pane in front, or its field again. */
export function findInPane() {
  const id = frontOf(get());
  if (id && finders.has(id)) set((s) => ({ finds: { id, asked: (s.finds?.asked ?? 0) + 1 } }));
}
const E = "\x1b[";
const dim = (text: string) => `${E}2m${text}${E}0m`;
const ink = (code: number, text: string) => `${E}${code}m${text}${E}0m`;

const CODE = [
  "import { KEY, parse, type Session } from \"./keep\";", "", "/** The session this window has, or none. */", "export function readSession(from: Storage): Session | undefined {",
  "  const held = from.getItem(KEY);", "  if (held === null) return undefined;", "  const session = parse(held);", "  return session.until < Date.now() ? undefined : session;", "}", "",
  "export function keepSession(session: Session, into: Storage) {", "  into.setItem(KEY, JSON.stringify(session));", "}", "", "export function endSession(from: Storage) {", "  from.removeItem(KEY);", "}", "",
  "/** Told when another window signs in or out. */", "export function onSession(told: (now: Session | undefined) => void) {", "  const heard = (event: StorageEvent) => {", "    if (event.key === KEY) told(readSession(localStorage));", "  };",
  "  addEventListener(\"storage\", heard);", "  return () => removeEventListener(\"storage\", heard);", "}", "", "export const DAYS = 14;", "", "export function until(days = DAYS) {", "  return Date.now() + days * 86_400_000;", "}",
];
const DIFF = [
  `${E}1mdiff --git a/src/login/session.ts b/src/login/session.ts${E}0m`, `${E}1m--- a/src/login/session.ts${E}0m`, `${E}1m+++ b/src/login/session.ts${E}0m`, ink(36, "@@ -1,6 +1,9 @@ import { KEY, parse } from \"./keep\";"),
  " export function readSession(from: Storage) {", ink(31, "-  return JSON.parse(from.getItem(KEY)!);"), ink(32, "+  const held = from.getItem(KEY);"), ink(32, "+  if (held === null) return undefined;"), ink(32, "+  const session = parse(held);"), ink(32, "+  return session.until < Date.now() ? undefined : session;"), " }", " ",
  " export function keepSession(session: Session) {", ink(31, "-  localStorage.setItem(KEY, session);"), ink(32, "+  localStorage.setItem(KEY, JSON.stringify(session));"), " }",
  `${E}1mdiff --git a/src/login/session.test.ts b/src/login/session.test.ts${E}0m`, ink(36, "@@ -0,0 +1,14 @@"), ink(32, "+test(\"a missing session is no session\", () => {"), ink(32, "+  expect(readSession(empty)).toBeUndefined();"), ink(32, "+});"), ink(32, "+"), ink(32, "+test(\"an old session is no session\", () => {"), ink(32, "+  expect(readSession(old)).toBeUndefined();"), ink(32, "+});"),
  ink(32, "+"), ink(32, "+test(\"a kept session is read back\", () => {"), ink(32, "+  keepSession(mine, store);"), ink(32, "+  expect(readSession(store)).toEqual(mine);"), ink(32, "+});"),
];
const TALK = [
  "> Keep people signed in after a reload", "", `${ink(32, "●")} I'll look at how the session is read now.`, "", `${ink(32, "●")} Read src/login/session.ts ${dim("(32 lines)")}`, `${ink(32, "●")} Read src/login/keep.ts ${dim("(18 lines)")}`, "",
  `${ink(32, "●")} The session is parsed without a check, so an empty`, "  store throws. I'll return nothing instead, and write", "  a test for a missing one and for an old one.", "", `${ink(32, "●")} Update src/login/session.ts`, `  ${dim("4 lines added, 1 removed")}`, "",
];
const ruled = (cols: number) => dim("─".repeat(cols));

export type Program = "editor" | "diff" | "prompt" | "fresh" | "shell" | "talk";
/** The whole screen for this size, and where the cursor is left. */
function page(program: Program, cols: number, rows: number, id: string): string {
  const cut = (text: string) => (text.length > cols ? `${text.slice(0, cols - 1)}…` : text);
  if (program === "editor") {
    const body = CODE.slice(0, rows - 2).map((one, at) => `${dim(String(at + 1).padStart(3))} ${one.slice(0, cols - 4)}`);
    while (body.length < rows - 2) body.push(ink(34, "~"));
    const at = Math.min(8, rows - 3);
    return `${E}?1049h${E}2J${E}H${E}7m${cut(" session.ts  keep.ts  session.test.ts").padEnd(cols)}${E}0m\r\n${body.join("\r\n")}\r\n${E}7m${cut(" INSERT  src/login/session.ts").slice(0, cols - 7).padEnd(cols - 7)}  8,12 ${E}0m${E}${at + 1};16H`;
  }
  if (program === "diff") return `${E}?1049h${E}2J${E}H${DIFF.slice(0, rows - 1).map((one) => clip(one, cols)).join("\r\n")}${E}${rows};1H:`;
  if (program === "fresh") return `${dim(cut(`Claude Code, in ${wsOf(get())}. Say what to do.`))}\r\n\r\n> `;
  if (program === "shell") return `${ink(32, "web-shop")} $ npm test\r\n\r\n ${ink(32, "✓")} ${clip(`src/login/session.test.ts ${dim("(3 tests)")}`, cols - 3)}\r\n ${ink(32, "✓")} src/login/keep.test.ts ${dim("(5 tests)")}\r\n\r\n 8 passed\r\n\r\n${ink(32, "web-shop")} $ `;
  const command = askedIn(id)?.command ?? "npm test -- --coverage";
  const asks = [ruled(cols), `${E}1m${asksIn(id) || "Run this command?"}${E}0m`, "", ...byWords(`  ${command}`, cols).split("\r\n"), "", `${ink(36, "❯ 1. Yes")}`, `  2. Yes, and don't ask again for ${command.split(" ").slice(0, 2).join(" ")}`, "  3. No, and say what to do instead"];
  return `${[...TALK, ...asks].map((one) => clip(one, cols)).join("\r\n")} `;
}
/** Cuts a coloured line at so many letters. */
function clip(line: string, cols: number) {
  let left = cols, out = "";
  // eslint-disable-next-line no-control-regex
  for (const part of line.split(/(\x1b\[[\d;]*m)/)) {
    if (part.startsWith("\x1b")) { out += part; continue; }
    out += part.slice(0, Math.max(0, left));
    left -= part.length;
  }
  return `${out}${E}0m`;
}

/** Written and drawn at once. xterm draws a frame later by itself, and that frame was empty (180). PROTOTYPE: through its inner parts;
 *  the app would keep the old text until `onRender`. `__late` is the planted fault of one/jumps.mjs. */
/** Lines that are too long break between words, as a harness breaks its own; what follows stands under the first word. */
function byWords(text: string, cols: number): string {
  return text.split("\r\n").map((line) => {
    if (line.includes("\b") || line.replace(/\x1b\[[\d;]*m/g, "").length <= cols) return line;
    const plain = line.replace(/\x1b\[[\d;]*m/g, "");
    // A rule across the page is as long as the page.
    if (/^─+$/.test(plain)) return line.replace(plain, plain.slice(0, cols));
    const under = /^ *(?:[●✻>⏺] )?/.exec(line.replace(/\x1b\[[\d;]*m/g, ""))![0].length;
    let out = "", at = 0;
    for (const word of line.match(/ +|[^ ]+/g) ?? []) {
      const wide = word.replace(/\x1b\[[\d;]*m/g, "").length;
      if (at > under && at + wide > cols) { out = `${out.replace(/ +$/, "")}\r\n${" ".repeat(under)}`; at = under; if (word.trim() === "") continue; }
      out += word; at += wide;
    }
    return out;
  }).join("\r\n");
}
function drawNow(pane: Terminal, text: string) {
  const core = (pane as unknown as { _core?: { writeSync?: (data: string) => void; _renderService?: { _renderRows?: (from: number, to: number) => void } } })._core;
  if ((window as { __late?: boolean }).__late || !core?.writeSync) return pane.write(text);
  core.writeSync(text);
  core._renderService?._renderRows?.(0, pane.rows - 1);
}
/** See-through, in the theme's own colour: text on an inverse bar takes the ground's colour. */
const clear = (theme: Theme) => {
  const own = xtermTheme(theme);
  return { ...own, background: `${(own.background ?? "#000000").slice(0, 7)}00`, overviewRulerBorder: "#00000000" };
};

/** What this chat asks, in the words its ask has. */
const asksIn = (id: string) => askedIn(id)?.q.replaceAll("`", "") ?? "";
/** Its question and, when it is about a command, that command under it: what the card names stands in the terminal too (59.5). */
const asksWith = (id: string) => { const one = askedIn(id); return one?.command ? `${asksIn(id)}\r\n\r\n  ${plain(one.command)}` : asksIn(id); };

export function Term({ id, name, program, theme, front }: { id: string; name: string; program: Program; theme: Theme; front: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const looks = useRef(theme);
  looks.current = theme;
  const made = useRef<Terminal>(null);
  useLayoutEffect(() => {
    const pane = new Terminal({
      fontFamily: terminalFont(), theme: clear(looks.current), ...xtermLook(looks.current, true),
      fontSize: 13, allowTransparency: true, allowProposedApi: true, scrollback: 2000, overviewRuler: { width: 6 }, cursorBlink: false,
    });
    const fit = new FitAddon();
    pane.loadAddon(fit);
    const finder = new SearchAddon();
    pane.loadAddon(finder);
    finders.set(id, finder);
    pane.open(box.current!);
    made.current = pane;
    // As the window's keys go past a harness: the terminal never sees these.
    pane.attachCustomKeyEventHandler((event) => !ours(event));
    pane.textarea?.setAttribute("role", "textbox");
    terms.set(id, pane);
    shown.set(id, pane);
    pane.registerLinkProvider({ provideLinks: (y, give) => {
      const chat = get().chats[id], file = chat?.edited, text = pane.buffer.active.getLine(y - 1)?.translateToString(true) ?? "", at = file && program === "talk" ? text.indexOf(file) : file && /:new\d+$/.test(id) ? text.indexOf(file) : -1;
      if (!file || at < 0) return give(undefined);
      return give([{ range: { start: { x: at + 1, y }, end: { x: at + file.length, y } }, text: file, activate: () => { const branch = branchOf(chat)?.name; if (chat.here || chat.state === "ended") putFin(id, { on: "changes", seen: clock() }); else if (branch) openPage("diff", branch); } }]);
    } });
    let drawn = "", asked = askedIn(id);
    const draw = () => {
      if (box.current === null || box.current.clientHeight < 20) return;
      fit.fit();
      const now = `${pane.cols}x${pane.rows}`;
      if (now === drawn) return;
      drawn = now;
      // In the stream, not `reset()`: a page still being read would be drawn after that.
      drawNow(pane, `\x1bc${program === "talk" ? byWords(`${screenFor(get().chats[id], asksWith(id))}${told.get(id) ?? ""}`, pane.cols) : `${page(program, pane.cols, pane.rows, id)}${told.get(id) ?? ""}`}`);
      box.current.dispatchEvent(new CustomEvent("sized", { bubbles: true }));
    };
    draw();
    // Answered: the terminal goes on with the answer, as its program would.
    const heard = new Set(q().ended.map((one) => one.ask.id));
    const deaf = listen(() => {
      // Its question has other words now: the terminal and the line over it say the same ones.
      const now = askedIn(id), other = now?.id === asked?.id && (now?.command !== asked?.command || now?.q !== asked?.q);
      asked = now;
      if (other) { drawn = ""; draw(); }
      for (const one of q().ended) {
        if (heard.has(one.ask.id)) continue;
        heard.add(one.ask.id);
        if (program === "talk" && one.ask.chat === id && one.how === "answered" && one.ask.kind !== "stopped" && !/:new\d+$/.test(id)) tell(id, `${one.says.replace(/^Answered: /, "").replaceAll("`", "")}\r\n\r\n${ink(33, "✻")} Working… \r\n\r\n> `);
      }
    });
    const seen = new ResizeObserver(draw);
    seen.observe(box.current!);
    pane.onData((data) => {
      typed();
      // What the person sends is their last word to the chat.
      const line = lines.get(id) ?? "";
      if (data === "\r") return void sent(id);
      if (data.startsWith("\x1b") || (data === "\x7f" && line === "")) return;
      lines.set(id, data === "\x7f" ? line.slice(0, -1) : line + data);
      tell(id, data === "\x7f" ? "\b \b" : data);
    });
    return () => { deaf(); seen.disconnect(); if (terms.get(id) === pane) { terms.delete(id); shown.delete(id); finders.delete(id); } pane.dispose(); };
  }, [id, program]);
  useLayoutEffect(() => { if (made.current) made.current.options.theme = clear(theme); }, [theme]);
  return <div ref={box} className="n-term" data-front={front || undefined} role="group" aria-label={`Terminal of ${name}`} />;
}

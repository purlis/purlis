// PROTOTYPE (#10888), throwaway: never merged.
import type { ThemeInForce } from "../src/bindings";
import darkPicture from "./specimen/calm-dark-chromium.png?inline";
import lightPicture from "./specimen/calm-light-chromium.png?inline";
import type { Answers } from "./answer-types";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import quiet from "virtual:quiet-answers";
import faces from "virtual:purlis-faces";
import { themes } from "virtual:purlis-handed";
import type { Moved } from "../src/bindings";
import type { Scene } from "./scenes";
import * as world from "./world";
import { answers } from "./more";

type Args = Record<string, unknown>;

/** The invented core: answers what draws something, and `quiet` answers the rest. */
export function invent(scene: Scene, light: boolean): void {
  const { size } = scene;
  const listeners = new Map<string, number[]>();
  const internals = () =>
    (
      window as unknown as {
        __TAURI_INTERNALS__: { runCallback(id: number, data: unknown): void };
      }
    ).__TAURI_INTERNALS__;
  const say = (event: string, payload: unknown) => {
    for (const handler of [...(listeners.get(event) ?? [])])
      internals().runCallback(handler, { event, id: 1, payload });
  };
  const roots = Array.from({ length: size.projects }, (_, n) => world.rootOf(n));
  const at = (args: Args) => Math.max(0, roots.indexOf(String(args.plane ?? roots[0])));
  const answered = new Set<string>();
  const asks = (args: Args) => ({
    plane: String(args.plane),
    with_asking_chat: [],
    asks: world.asksWaiting(at(args), size).filter((one) => !answered.has(one.ask)),
  });
  const known: Answers = {
    ...answers(size),
    plane_at_launch: () => ({ plane: null, from: null, why: null }),
    planes_to_restore: () => ({
      windows: size.projects ? [{ planes: roots, active: 0 }] : [],
      dropped: [],
      gone: [],
    }),
    open_planes: () => roots,
    open_plane: ({ path }) => {
      const back = world.chatsOf(Math.max(0, roots.indexOf(String(path))), size).length;
      setTimeout(() =>
        say("project-ready", { plane: path, outcome: { kind: "ready", back, wanted: back } }),
      );
      return { plane: path, ask: null };
    },
    plane_sidebar: (args) => {
      const project = at(args);
      const chats = world.chatsOf(project, size);
      const many = project === 0 ? size.workspaces : Math.min(3, size.workspaces);
      return {
        root: args.plane,
        personas: world.PERSONAS,
        persona: "steward",
        unfiled: [],
        workspaces: world.WORKSPACES.slice(0, many).map((name, w) => ({
          name,
          path: `${String(args.plane)}/workspaces/${name}`,
          vision: "People finish what they came to do, first time.",
          open_todos: size.noise ? 3 + w * 2 : 1,
          colour: world.COLOURS[w % 8],
          live: w === 2,
          chats: chats.filter((one) => one.workspace === name).map((one) => one.chat),
        })),
      };
    },
    opened_chats: (args) => world.chatsOf(at(args), size).map((one) => one.chat),
    running_sessions: (args) => world.chatsOf(at(args), size).map((one) => one.chat.session),
    reopened_layout: (args) => world.layoutOf(at(args), size),
    chat_states: (args) => world.statesOf(at(args), size),
    chat_doings: (args) => world.doingsOf(at(args), size),
    chats_noticed: (args) => world.noticedOf(at(args), size),
    asks_waiting: asks,
    pending_asks: asks,
    answer_ask: (args) => {
      answered.add(String(args.ask));
      setTimeout(() => say("asks-changed", { plane: args.plane }), 50);
      return null;
    },
    inbox_updates: (args) => world.updatesOf(at(args), size),
    alerts_everywhere: () =>
      roots.map((plane, n) => ({
        plane,
        alerts: n === 0 ? world.alertsOf(size) : [],
        stopped: null,
      })),
    workspace_panels: (args) => world.panelsOf(at(args), String(args.workspace), size),
    finished_tasks: (args) => world.finishedOf(at(args), size),
    dispatches: (args) => ({
      rows: world.dispatchesOf(at(args), size),
      not_started: [],
      undrawn: 0,
    }),
    title_bar_room: () => ({ overlaid: true, reserved: 78 }),
    watch_session: (args) => {
      const session = Number(args.session);
      const chat = world.chatsOf(at(args), size).find((one) => one.chat.session === session);
      const state = world.statesOf(at(args), size).find((one) => one.session === session)?.state;
      const text = world.screenOf(chat?.chat.name ?? "", state ?? "waiting");
      const bytes = new TextEncoder().encode(text);
      const { id } = args.output as { id: number };
      setTimeout(() => internals().runCallback(id, { index: 0, message: bytes.buffer }));
      return { view: session, columns: 80, rows: 40, scrollback: 1000, newline: null, older: 0 };
    },
    theme_font: ({ asset }) => faces[String(asset)] ?? null,
    // The window's own picture stands for every theme's: only the shipped colours are drawn here.
    theme_specimen: ({ appearance }) => ({
      png: (appearance === "light" ? lightPicture : darkPicture).split(",")[1],
      width: 960, height: 540, millis: 40, appearance: appearance === "light" ? "light" : "dark",
    }),
    theme_in_force: () => inForce(light),
    theme_in_force_at: () => inForce(light),
  };
  // What a session can read from the console: every command asked, and any this build of the
  // prototype has no answer for.
  const asked: string[] = [];
  const unknown = new Set<string>();
  Object.assign(window, { purlisPrototype: { say, asked, unknown } });
  mockWindows("main");
  mockIPC((cmd, given) => {
    const args = (given ?? {}) as Args;
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      listeners.set(event, [...(listeners.get(event) ?? []), handler]);
      return handler;
    }
    if (cmd === "plugin:event|unlisten") {
      const { event, eventId } = args as { event: string; eventId: number };
      listeners.set(
        event,
        (listeners.get(event) ?? []).filter((one) => one !== eventId),
      );
      return null;
    }
    if (cmd.startsWith("plugin:")) return null;
    asked.push(cmd);
    const answer = Object.hasOwn(known, cmd) ? (known as Record<string, (args: Args) => unknown>)[cmd] : undefined;
    if (answer !== undefined) return answer(args);
    if (!Object.hasOwn(quiet, cmd)) unknown.add(cmd);
    return structuredClone(quiet[cmd] ?? null);
  });
  if (scene.live) setInterval(liven, 700);
  let tick = 0;
  /** One chat of the front project moves: it starts working, or stops. */
  function liven() {
    tick += 1;
    const states = world.statesOf(0, size);
    const one = states[(tick * 7) % states.length];
    if (one.needs_you) return;
    const told: Moved = {
      ...one,
      state: tick % 2 ? "running" : "waiting",
      moved_at: Date.now(),
      sequence: 1_000 + tick,
    };
    say("chat-events", { plane: one.plane, events: [{ kind: "moved", told }] });
  }
}

const inForce = (light: boolean): ThemeInForce => ({
  theme: themes.purlis[light ? "light" : "dark"] as ThemeInForce["theme"],
  complaints: [],
  follows_system: false,
  floors: null,
  options: [],
  refused: null,
  review: null,
  draft: null,
  mine: [],
});

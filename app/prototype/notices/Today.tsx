// PROTOTYPE (#10907), throwaway: never merged. Today's own cards for a command, a login, a question
// and a merge: the app's Inbox itself, with what the core would send it. Its presses go nowhere.
import { useState } from "react";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import quiet from "virtual:quiet-answers";
import type { Shown } from "../../src/bindings";
import { Inbox } from "../../src/Inbox";

let mocked = false;
/** The app's parts ask a core; here every question gets the quiet answer the window's page uses. */
function core() {
  if (mocked) return;
  mocked = true;
  mockWindows("main");
  mockIPC((cmd) => {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd in quiet) return structuredClone((quiet as Record<string, unknown>)[cmd]);
    return null;
  });
}
const PLANE = "/made-up/lantern";
const HEAD = "4be1c07d92aa77e0c41f29d8b6a3055c1f8e2d00";
const allowDeny = (yes = "Allow", no = "Deny") => [{ id: "allow", label: yes, allows: true }, { id: "deny", label: no, allows: false }];
function shownOf(kind: string, says: string): Shown {
  const base = { session: 8, ask: `${kind}-8`, says, chain: ["checkout-flow"], since: Math.floor(Date.now() / 1000) - 240 };
  if (kind === "permission") return { ...base, says: `Run: ${says}`, source: "permission", options: allowDeny(), answer: { via: "hook" } } as Shown;
  if (kind === "question") return { ...base, last_message: `${says} Which rounding is right?`, source: "question", options: [{ id: "1", label: "Half to even", allows: false }, { id: "2", label: "Half up", allows: false }], answer: { via: "in-its-pane" } } as unknown as Shown;
  if (kind === "login") return {
    ...base, says: "Log in to shop.example.com", source: "browser-login", options: [{ id: "allow-once", label: "Allow once", allows: true }, { id: "allow-always", label: "Always allow", allows: true }, { id: "keep", label: "Don't allow", allows: false }],
    answer: { via: "browser-login", shown: "one" },
    login: {
      domain: "shop.example.com", path: "/admin/login", form: "shop.example.com", registrable: "example.com", form_registrable: "example.com", vault: "team", user_key: "username", key: "password",
      warnings: ["This is the first login to shop.example.com from this project."], line: "shop-login = { vault = \"team\", browser = \"https://shop.example.com/admin/login\", user = \"username\", key = \"password\" }", under: "[sandbox.personas.qa] tools", no_always: null, vault_too: false,
    },
  } as unknown as Shown;
  return {
    ...base, ask: `merge:8:acme/web-shop#482@${HEAD}`, says: "Merge request 482 of acme/web-shop at 4be1c07d92aa? There is no undo.", source: "merge-hold",
    options: [{ id: "merge", label: "Merge", allows: true }, { id: "dont-merge", label: "Don't merge", allows: false }],
    answer: {
      via: "merge-hold", repo: "acme/web-shop", number: 482, head: HEAD, queues: false, performing: null,
      facts: {
        title: "Fix the login page", author: "sam", base: "main", checks: "PASSED", by_required: true, required_unread: false, required_refused: null, unconfirmed: [], app_unchecked: false, waiting: [], failed: [], other_red: ["lint"],
        changed: null, question: 1, read_at: Math.floor(Date.now() / 1000) - 60, ruleset: "none", ruleset_why: null, lock_changed: false, unaccepted: false, reason: null, owner: null, vouch: null, look: "not-viewed", approved_by: null, since_viewed: null, pushed_here: true, digest: "d",
      },
    },
    risk: { class: "merge", why: "Merges request 482 of acme/web-shop at 4be1c07 into main, with no undo", confirm: "Merge request 482 of acme/web-shop at 4be1c07 into main?" },
  } as unknown as Shown;
}
export function TodayAsk({ kind, says }: { kind: string; says: string }) {
  const [asks] = useState(() => { core(); return [shownOf(kind, says)]; });
  return <div className="n-today n-today-inbox"><Inbox part="asks" plane={PLANE} asks={asks} onGo={() => undefined} onLeave={() => undefined} /></div>;
}

// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { menuRowKey } from "./keys/registry";
import { MenuShortcuts } from "./ui/menu/Menu";
import { attach } from "./bench";
import { attachProbe } from "./openProbe"; // [PROBE-10589]
import { listenForLayoutChanges, settleLayout } from "./regions";
import { keepTheirOrder } from "./commandOrder";
import { startTheSwitchClock } from "./switchClock";
import { tellWhereStuck } from "./tellWhereStuck";
import { watchTheAnswers } from "./answerWatch";
import { followTheLanes } from "./reads";
import { watchForStalls } from "./slowLog";
import { watchTheFramesOutsideScenarioTests } from "./whenDrawing";
import { drawWindowText, listenForSizeKeys, onTextSizes, textSizes } from "./textSize";
import {
  DEFAULT_THEME,
  drawIn,
  fetchFacesWith,
  holdFacesForTheFirstFrame,
  personInForce,
} from "./theme/theme";
import { sayAppearance } from "./appearance";
import { fetchFace } from "./theme/faces";
import { firstFollowsSystem, firstFrameOnce } from "./windowprefs";
import { drawNatively } from "./theme/native";
import { arriveAtOnceInScenarioTests } from "./theme/motion";
import { partsLand } from "./theme/partsLater";
import { WindowBoundary } from "./DrawingBoundary";
import { watchWindowErrors } from "./windowErrors";

// An error the window does not catch is handed to the core, which sends it as a Crash report
// only with the person's yes (`windowErrors.ts`, #5690). First, so an error on the way to the
// first frame is caught too.
watchWindowErrors(window);

// The window's colours, before anything is rendered and therefore before anything is painted:
// the theme the levels choose for the project and workspace the window was created on (#2602),
// resolved once by the core's theme engine before the window existed and handed to it with the
// window (`windowprefs.ts`), so nothing is read or asked on the way to the first frame — the only
// arrangement ADR 0026's 2 s cold start can afford. The native window was created in the same
// answer, and the window's later ask of what is in force answers it again: nothing is repainted.
// A theme's parts still being measured when the window was created land apart (#4337, #4410):
// the frame says so, and the window asks below, with no wait on the restore.
// A theme's fonts are asked for by digest after the frame (`theme/faces.ts`, #2326): the first
// frame is drawn in each family list's fallback, and nothing waits for a face.
fetchFacesWith(fetchFace);
// Its faces wait for the first frame to be on screen (`App.tsx` lets them go), so decoding them
// is never on the way to it (ADR 0026, #3034).
holdFacesForTheFirstFrame();
const frame = firstFrameOnce();
const first = frame?.theme ?? DEFAULT_THEME;
drawIn(first);
// The window was created in this theme's native appearance and colour (`nativewindow.rs`);
// it is told again, for what only the page knows: the system's appearance a theme that follows
// it is drawn in, and `prefers-contrast` where the core read no contrast (#2328, #2582).
drawNatively(first, firstFollowsSystem());
// The person's density and fonts were drawn with it, as the engine read them from the layout
// file (`appearance.ts`); what it had to put right is said.
sayAppearance(personInForce().complaints);

// The window's text size, for the same reason and from the same place: the layout file the
// window was handed (`textSize.ts`, charter-app#283). The root's font size is what every `rem`
// in the stylesheet is measured by, so the whole window is drawn at it from the first frame,
// and again whenever it changes. The size keys — ⌘/Ctrl with =, - and 0 — are listened for on
// the window from here on, so they work before any project is open.
drawWindowText(textSizes().window);
onTextSizes((sizes) => drawWindowText(sizes.window));
listenForSizeKeys(window);

// What another window writes to the layout file is put in force here too (#9988): each window
// writes only the keys it changed and tells every window so.
listenForLayoutChanges();

// In a scenario-test build only, WebdriverIO's window-side plugin, which its Tauri service
// looks for. `vite build --mode e2e` is the only build that sets this.
if (import.meta.env.VITE_E2E) void import("@wdio/tauri-plugin");
// And in that build an overlay is drawn at once, not faded in: WebKit suspends a fade while the
// window is hidden, which would leave a dialog unseen and a popover that never goes (#4351).
arriveAtOnceInScenarioTests(document.documentElement, Boolean(import.meta.env.VITE_E2E));

// The seam `tools/bench.mjs` measures the window through, in that same build and no other.
attach();
attachProbe(); // [PROBE-10589]

// The core's answers that read and change the same thing, in the order they were asked
// (`commandOrder.ts`): the core answers them off the window's thread.
keepTheirOrder();

// What each project switch took in this window, for the doctor's dialog (`switchClock.ts`).
startTheSwitchClock();

// Where the person gets stuck on a screen of Usage data's list (`ui/gettingStuck.ts`).
tellWhereStuck();

// A command the core has not answered for a while is said on the window's line, and a failed
// scenario test reads which (`answerWatch.ts`).
watchTheAnswers();

// The window's one store of the core's reads (`reads.ts`): an identical read is asked once per
// moment, its answer shared by every reader, since every command waits in one queue in the core.
// A change asked in a lane drops the reads of its lane in flight, and asks them again behind it.
// After the lanes and the timing, so a change is followed as the core is sent it, and one shared
// answer is timed once.
followTheLanes();

// The parts the frame was drawn without, watched like any answer, on no one's way to the first
// paint: the core is measuring them off the window's thread already.
if (frame !== undefined) void partsLand(frame);

// Every answer of a second or more, and every stall of the window's thread of 200 ms or more,
// written to a log in the app's log folder, so a slow moment can be read afterwards
// (`slowLog.ts`).
watchForStalls();

// Whether the window is being drawn, so what the core tells a window hidden, or dark with the
// display asleep or the screen locked, is caught up once it is drawn again (`whenDrawing.ts`). Not
// in a scenario-test build, whose window is often behind another and must still hear (#4351).
watchTheFramesOutsideScenarioTests(Boolean(import.meta.env.VITE_E2E));

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {/* The last resort: an error in no pane and no split still leaves a way on (#10944). */}
    <WindowBoundary>
      {/* Every menu's row says the key the key registry holds for its act (#2921, N25). */}
      <MenuShortcuts.Provider value={menuRowKey}>
        <App />
      </MenuShortcuts.Provider>
    </WindowBoundary>
  </React.StrictMode>,
);

// The theme an approved extension contributes, if one does, is drawn by `App` once it knows which
// project is in front — that project decides whose (ADR 0048) — and so after the render above,
// never before it: it is a disk read and a fingerprint of every file each installed extension
// declares (ADR 0041's named cost), which must not sit between the process starting and the
// first frame.

// What the layout file cost, said in the Inbox, and the one-time move of the arrangement
// web storage used to hold into the file. After the render for the same reason: the first frame
// was already drawn from what the window was handed.
void settleLayout();

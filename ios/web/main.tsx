// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import "../../app/.storybook/handed";
import "../../app/src/styles.css";
import "./phone.css";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { DEFAULT_THEME, drawIn } from "../../app/src/theme/theme";
import { inTheApp, probe, tell, type Probe } from "./bridge";
import { Inbox } from "./Inbox";
import { measure } from "./measure";
import { SAMPLE } from "./sample";

// The theme a window is handed, whole, in the bundle. Its faces are not fetched: the page draws
// in each family list's fallback, the system's font.
drawIn(DEFAULT_THEME);

function Phone() {
  const [found, setFound] = useState<Probe>();
  const [trouble, setTrouble] = useState<string>();
  useEffect(() => {
    // Two frames on, the first one has been painted.
    requestAnimationFrame(() => requestAnimationFrame(() => void tell("drawn")));
    probe(SAMPLE).then(setFound, (why: unknown) =>
      setTrouble(why instanceof Error ? why.message : String(why)),
    );
  }, []);
  return <Inbox snapshot={SAMPLE} found={found} trouble={trouble} />;
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <Phone />
  </StrictMode>,
);

if (inTheApp() && location.hash === "#measure") setTimeout(() => void measure(), 1_500);

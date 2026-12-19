// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import "../../app/.storybook/handed";
import "../../app/src/styles.css";
import "./phone.css";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { DEFAULT_THEME, drawIn } from "../../app/src/theme/theme";
import { hello, link, pairing, type Hello } from "./bridge";
import { Inbox } from "./Inbox";

// The theme a window comes up in, whole, in the bundle: the launch screen is its ground
// (`launch-ground.mjs`). Its faces are not fetched: the page draws in each family list's
// fallback, the system's font.
drawIn(DEFAULT_THEME);

function Phone() {
  const [said, setSaid] = useState<Hello>();
  useEffect(() => {
    // Outside the app nothing answers, and the line is left out.
    hello().then(setSaid, () => undefined);
  }, []);
  return <Inbox hello={said} pairing={pairing} link={link} />;
}

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <Phone />
  </StrictMode>,
);

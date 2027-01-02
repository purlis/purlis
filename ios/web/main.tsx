// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import "../../app/.storybook/handed";
import "../../app/src/styles.css";
import "./phone.css";
import { StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { lookOf, type Look } from "../../app/src/phone/look";
import { hearWhereStuck } from "../../app/src/ui/gettingStuck";
import { hello, keepLook, link, pairing, usageData, type Hello } from "./bridge";
import { Inbox } from "./Inbox";
import { drawLook } from "./look";
import { followTextSize } from "./textSize";

function Phone({ said }: { said?: Hello }) {
  const [look, setLook] = useState<Look>(lookOf(said?.look));
  return (
    <Inbox
      hello={said}
      pairing={pairing}
      link={link}
      usageData={usageData}
      look={look}
      onLook={(to) => {
        setLook(to);
        drawLook(to);
        // Outside the app nothing keeps it, and it holds until the page goes.
        keepLook(to).catch(() => undefined);
      }}
    />
  );
}

/** Drawn once the app has said which theme it keeps, so the first frame is in it: the launch
 *  screen is a theme's ground until then (`launch-ground.mjs`). The faces are not fetched: the
 *  page draws in each family list's fallback, the system's font. */
function begin(said?: Hello) {
  drawLook(lookOf(said?.look));
  createRoot(document.getElementById("root") as HTMLElement).render(
    <StrictMode>
      <Phone said={said} />
    </StrictMode>,
  );
}

followTextSize();
// Counted under a standing yes to this phone's own Usage data, and dropped otherwise (#10713).
hearWhereStuck(usageData.gotStuck);
// Outside the app nothing answers, and what it would say is left out.
hello().then(begin, () => begin());

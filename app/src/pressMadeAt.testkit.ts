// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createEvent, fireEvent } from "@testing-library/react";

/**
 * **The pointer moves twice, a while apart, on a page that is not held up** (#11194), each event
 * dated `ahead` of the page's clock: what the page hears before most presses, and learns from how
 * far the events' clock is from its own. `passes` lets time go by.
 */
export function movesCalmly(passes: (ms: number) => void, ahead = 0) {
  for (const wait of [1_100, 0]) {
    const event = createEvent.pointerMove(document.body, { pointerId: 1, pointerType: "mouse" });
    Object.defineProperty(event, "timeStamp", { value: performance.now() + ahead });
    fireEvent(document.body, event);
    passes(wait);
  }
}

/**
 * **A press the hand made at `at`, handled now** (#11194): each of its events carries the time the
 * hand made it, as a browser's do, however long the page took to come to it. A test holds the page
 * up by letting its clock go on between the two.
 */
export function pressMadeAt(
  way: HTMLElement,
  at: number,
  by: "pointer" | "Enter" | " " | "no pointer and no key" = "pointer",
) {
  const sends = (event: Event) => {
    Object.defineProperty(event, "timeStamp", { value: at });
    fireEvent(way, event);
  };
  if (by === "pointer") {
    const mouse = { button: 0, detail: 1 };
    const pointer = { ...mouse, pointerId: 1, pointerType: "mouse", width: 1, height: 1 };
    sends(createEvent.pointerDown(way, { ...pointer, buttons: 1, pressure: 0.5 }));
    sends(createEvent.mouseDown(way, { ...mouse, buttons: 1 }));
    sends(createEvent.pointerUp(way, pointer));
    sends(createEvent.mouseUp(way, mouse));
    sends(createEvent.click(way, mouse));
  } else if (by === "no pointer and no key") {
    sends(createEvent.click(way, { button: 0, detail: 0 }));
  } else {
    const key = { key: by, code: by === " " ? "Space" : by };
    sends(createEvent.keyDown(way, key));
    sends(createEvent.keyUp(way, key));
  }
}

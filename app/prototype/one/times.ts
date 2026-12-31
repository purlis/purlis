// PROTOTYPE (#10909), throwaway: never merged. One table of every time that belongs to a person, each with its reason. Motion has
// its own three (100, 150, 200). Imports nothing, so that every part can read it.
/** To read what stands there: a yes, a button that says another thing now, a place that was moved. No press counts sooner. */
export const SIGHT = 1500;
/** A press that was meant once: the same place takes no second one of the same pointer. A slow double press takes this long. */
export const TWICE = 1800;
/** The next piece's button takes no press that was made in the rush of the last one. */
export const NEXT = 500;
/** A busy sign that came is seen, never a flash. */
export const SEEN = 1000;
/** ⌘ held down, and nothing else pressed: long enough that no shortcut shows the keys on its way. */
export const HELD = 600;
/** After the last key: one who writes is not disturbed in the middle of a word. */
export const STILL = 1500;

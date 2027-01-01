// PROTOTYPE (#10909), throwaway: never merged. The one list of keys: Help, the hover texts, ⌘K and "Hold Command" read it. `on`: what
// wears its key while ⌘ is held, seven things at most.
export const KEYLIST: { id: string; says: string; key: string; on?: string }[] = [
  { id: "do", says: "Do or find anything", key: "⌘K" },
  { id: "places", says: "Go to a file or a project", key: "⌘P" },
  { id: "asks", says: "Go to Asks, then to the next one", key: "⌘⇧I", on: '[data-view-icon="asks"]' },
  { id: "read", says: "Read, and the next finished chat", key: "⌘⇧D", on: ".w-pane[data-front] [data-main]" },
  { id: "start", says: "Start a chat", key: "⌘N", on: '[data-view="chats"] .w-head [aria-label^="Start"], [data-view="chats"] .w-head [aria-label^="New chat"]' },
  { id: "tab", says: "New tab", key: "⌘T", on: '.w-strip [aria-label="New tab"]' },
  { id: "tabs", says: "The next tab, the one before", key: "⌘⇧], ⌘⇧[" },
  { id: "find", says: "Find in the pane", key: "⌘F" },
  { id: "chats", says: "Chats", key: "⌘⇧C", on: '[data-view-icon="chats"]' },
  { id: "explorer", says: "Explorer", key: "⌘⇧E", on: '[data-view-icon="explorer"]' },
  { id: "search", says: "Search", key: "⌘⇧F", on: '[data-view-icon="search"]' },
  { id: "repos", says: "Repos", key: "⌃⇧G" },
  { id: "low", says: "Fold the lower part of this side", key: "⌘J" },
  { id: "sides", says: "Fold the left side, the right side", key: "⌘B, ⌥⌘B" },
  { id: "pane", says: "The next pane", key: "⌥⌘ and an arrow" },
  { id: "part", says: "The next part of the window. In a terminal it is the program's", key: "F6" },
  { id: "leave", says: "The next part, from a terminal too", key: "⌃Tab" },
  { id: "undo", says: "Undo the last act", key: "⌘Z" },
  { id: "text", says: "Text larger, smaller, as it comes", key: "⌘+, ⌘-, ⌘0" },
  { id: "settings", says: "Settings", key: "⌘,", on: '[aria-label="Settings"]' },
];
export const keyOf = (id: string) => KEYLIST.find((one) => one.id === id)?.key ?? "";

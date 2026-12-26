// PROTOTYPE (#10705). The surfaces, their variants, and what each one trades.
export type Drawn = {
  surface: string;
  variant: string;
  state: string;
  look: string;
  width: string;
};

type Variant = { id: string; label: string; why: string; recommended?: true };
type Surface = {
  id: string;
  label: string;
  variants: readonly Variant[];
  states?: readonly string[];
};

export const STATES = [
  { id: "unanswered", label: "Not answered" },
  { id: "on", label: "On" },
  { id: "off", label: "Just turned off" },
  { id: "dnt", label: "DO_NOT_TRACK" },
] as const;

export const SURFACES: readonly Surface[] = [
  {
    id: "question",
    label: "1 Question",
    variants: [
      {
        id: "a",
        label: "A Rows",
        recommended: true,
        why: "Today's dialog with one more row. Every word is in view beside its choice, and it stays one prompt.",
      },
      {
        id: "b",
        label: "B Side by side",
        why: "The sample and the privacy notice are beside the choices, so nothing opens over them. It is a wide dialog with more on it.",
      },
      {
        id: "c",
        label: "C One at a time",
        why: "The least to read at once, and one press each. It is three questions in a row, so it feels like more prompts.",
      },
      { id: "today", label: "Today", why: "What ships now, to compare the length with." },
    ],
  },
  {
    id: "notice",
    label: "2 Inbox Notice",
    variants: [
      {
        id: "a",
        label: "A Answer here",
        why: "Answered where it is read, in one press. It is the tallest thing in the Inbox.",
      },
      {
        id: "b",
        label: "B Opens the question",
        recommended: true,
        why: "Two short lines in the Inbox. Choose… opens the same row a new person sees, with nothing chosen.",
      },
      {
        id: "c",
        label: "C Goes to Settings",
        why: "Nothing new to build: the answer is only ever given in Settings. It takes the person away from the Inbox.",
      },
    ],
  },
  {
    id: "settings",
    label: "3 Settings",
    states: ["unanswered", "on", "off", "dnt"],
    variants: [
      {
        id: "a",
        label: "A Rows",
        recommended: true,
        why: "A page like every other in Settings, one row for each thing. Turning it off asks about sent data in a dialog.",
      },
      {
        id: "b",
        label: "B Ledger",
        why: "The bytes stand beside the list, so checking many sends is quick. The offer to delete stands on the page.",
      },
      {
        id: "c",
        label: "C One page with Reports",
        why: "Everything purlis sends in one place, with one sent list. It replaces the Reports group, which the spec keeps apart.",
      },
    ],
  },
  {
    id: "phone-question",
    label: "4 iPhone question",
    variants: [
      {
        id: "a",
        label: "A Its own screen",
        why: "Shown once between pairing and the Inbox, with room for every word. It is one more screen before the Inbox.",
      },
      {
        id: "b",
        label: "B Card in the Inbox",
        recommended: true,
        why: "Pairing ends in the Inbox as it does today, and the card waits there. Nothing stands in the way.",
      },
      {
        id: "c",
        label: "C Sheet",
        why: "Asked over the Inbox, answered or closed at once. It interrupts, and closing it means no.",
      },
    ],
  },
  {
    id: "phone-settings",
    label: "4 iPhone settings",
    states: ["unanswered", "on", "off"],
    variants: [
      {
        id: "a",
        label: "A In Settings",
        why: "The choice is in Settings itself, one press away. The rest opens as screens.",
      },
      {
        id: "b",
        label: "B A page of its own",
        recommended: true,
        why: "One row says how it stands and opens a page with everything. Settings stays short.",
      },
      {
        id: "c",
        label: "C Folds",
        why: "Everything opens in place, with no second screen. Settings gets long once a fold is open.",
      },
    ],
  },
];

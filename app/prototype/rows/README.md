# Rows and trees

**Prototype (#10913), throwaway: never merged.** In `app/`: `npm run rows` (opens `/rows.html`).

The striped bar switches what is shown (Chats, the four choices, nine states, Updates, Notices, Explorer, 520 chats), the theme, where the state stands, and the chevron. "Today" beside the new rows is the real window, cropped.

- Pictures without a server: `npm run rows:shoot -- --view chats,choices --theme dark,light --rebuild`.
- Every press, key, drag and scroll, by script: `node prototype/rows/try.mjs --rebuild`.
- `pictures/` holds the ones the ticket links to.

// PROTOTYPE (#10909), throwaway: never merged. What stands in each file, skill and vault of the sample: a press opens the thing that was
// pressed, never one page for all of them (67.1, 67.4, 67.5). Imports nothing.
const persona = (who: string) => `---\nname: ${who}\nharness: Claude Code\n---\n\n# ${who[0].toUpperCase()}${who.slice(1)}\n\nLooks after its part of the project, and says what it did and what is open.\n`;
const TEXTS: Record<string, string> = {
  "src/basket/keep.test.ts": 'import { expect, it } from "vitest";\nimport { keep, read } from "./keep";\n\nit("keeps a basket kept on this device", () => {\n  const device = new Map();\n  keep(device, { version: 3, items: ["cup"], since: 0 });\n  expect(read(device).items).toEqual(["cup"]);\n});\n',
  "src/basket/price.ts": 'import type { Line } from "./types";\n\n/** The sum of the lines, in cents. */\nexport const priceOf = (lines: Line[]): number =>\n  lines.reduce((sum, line) => sum + line.cents * line.many, 0);\n',
  "src/basket/BasketLine.tsx": 'import { priceOf } from "./price";\nimport type { Line } from "./types";\n\nexport const BasketLine = ({ line }: { line: Line }) => (\n  <li>\n    {line.name} <b>{priceOf([line])}</b>\n  </li>\n);\n',
  "src/search/shards.ts": '/** How many parts the index has. */\nexport const SHARDS = 12;\n\nexport const shardOf = (word: string): number => word.charCodeAt(0) % SHARDS;\n',
  "src/search/rank.ts": 'import type { Hit } from "./types";\n\n/** What was bought more often stands first. */\nexport const rank = (hits: Hit[]): Hit[] =>\n  [...hits].sort((a, b) => b.bought - a.bought);\n',
  "src/invoice/round.ts": '/** Half to even, per line. */\nexport function round(cents: number): number {\n  const low = Math.floor(cents), rest = cents - low;\n  if (rest !== 0.5) return Math.round(cents);\n  return low % 2 === 0 ? low : low + 1;\n}\n',
  "src/invoice/split.ts": 'import { round } from "./round";\n\n/** One invoice in two: the first takes what is left over. */\nexport const split = (cents: number): [number, number] => {\n  const half = round(cents / 2);\n  return [cents - half, half];\n};\n',
  "src/invoice/InvoiceTable.tsx": 'import type { Invoice } from "./types";\n\nexport const InvoiceTable = ({ all }: { all: Invoice[] }) => (\n  <table>\n    <tbody>{all.map((one) => <tr key={one.id}><td>{one.id}</td></tr>)}</tbody>\n  </table>\n);\n',
  "src/main.tsx": 'import { createRoot } from "react-dom/client";\nimport { Shop } from "./Shop";\n\ncreateRoot(document.getElementById("root")!).render(<Shop />);\n',
  "src/routes.ts": 'export const routes = {\n  home: "/",\n  basket: "/basket",\n  pay: "/pay",\n} as const;\n',
  "docs/basket.md": "# The basket\n\nA basket is kept for 30 days on the device it was filled on.\n\nIt goes when its person signs out.\n",
  "docs/release.md": "# How a release goes out\n\n1. The tests pass on main.\n2. A tag names the version.\n3. The notes say what changed for people.\n",
  "package.json": '{\n  "name": "storefront",\n  "private": true,\n  "scripts": {\n    "dev": "vite",\n    "test": "vitest run"\n  }\n}\n',
  "README.md": "# storefront\n\nThe shop people see.\n\n    npm install\n    npm run dev\n",
  "skills/review/SKILL.md": "---\nname: review\ndescription: A person asks to review a branch or a pull request.\n---\n\nRead the tests first. Say what is wrong, worst first.\n",
  "memory/branches.md": "# How we name branches\n\nWhat changes, in a few words: basket-survives-a-reload.\n",
  "memory/prices.md": "# Prices\n\nPrices are rounded half to even.\n",
  "purlis.toml": '[project]\nname = "lantern"\n\n[sandbox]\nhosts = ["registry.example.com"]\n',
};
/** At the project root the same name is another file. */
const ROOT_README = "# lantern\n\nThe personas, the skills and what is remembered. The code is in its repos.\n";
export function textOf(file: string, root = false): string {
  if (root && file === "README.md") return ROOT_README;
  const who = /^personas\/([^/]+)\/persona\.md$/.exec(file)?.[1];
  return who ? persona(who) : TEXTS[file] ?? `The prototype has no text for ${file}.\n`;
}

export type Secret = [name: string, size: string, when: string];
/** What each vault of the sample holds. One is read at the start, one when asked, one only after its app is unlocked. */
export const VAULTS: Record<string, { kind: string; starts: "open" | "waits" | "locked"; secrets: Secret[] }> = {
  github: { kind: "Keychain", starts: "open", secrets: [["GITHUB_TOKEN", "40", "12 Dec"], ["NPM_TOKEN", "36", "4 Dec"], ["DEPLOY_KEY", "411", "19 Nov"], ["SIGNING_KEY", "411", "19 Nov"]] },
  "staging-databases": { kind: "1Password", starts: "waits", secrets: [["CARD_TEST_KEY", "32", "24 Dec"], ["DATABASE_URL", "118", "2 Dec"], ["MAIL_TOKEN", "64", "19 Nov"], ["MAP_TILES_KEY", "40", "3 Nov"], ["WEBHOOK_SECRET", "48", "3 Nov"]] },
  "parcel-carriers": { kind: "1Password", starts: "locked", secrets: [["CARRIER_KEY", "40", "28 Nov"], ["LABEL_PRINTER_PIN", "8", "28 Nov"], ["TRACKING_TOKEN", "64", "5 Nov"]] },
};
export const STAGING = "staging-databases";

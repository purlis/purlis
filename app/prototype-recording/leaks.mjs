// PROTOTYPE for #10723. The leak tests' answers as one table: `node leaks.mjs`.
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
const out = fileURLToPath(new URL("out/", import.meta.url));
const ARMS = ["rrweb-default", "rrweb-strict", "posthog-default", "posthog-strict", "ours-exact", "ours-ids"];
const read = ARMS.filter((one) => existsSync(`${out}leaks-${one}.json`)).map((one) =>
  JSON.parse(readFileSync(`${out}leaks-${one}.json`, "utf8")),
);
const names = [...new Set(read.flatMap((one) => one.planted))].sort();
console.log(["marker", ...read.map((one) => one.arm)].join(" | "));
for (const name of names) {
  const cells = read.map((one) => {
    if (!one.planted.includes(name)) return "not planted";
    const found = Object.keys(one.leaked[name] ?? {});
    if (found.length === 0) return "-";
    const at = new Set(found.map((where) => (where.startsWith("snapshot") ? "S" : where.startsWith("change") ? "C" : "M")));
    return [...at].sort().join("");
  });
  console.log([name, ...cells].join(" | "));
}
console.log(["leaked", ...read.map((one) => `${Object.keys(one.leaked).length} of ${one.planted.length}`)].join(" | "));
console.log(["events/bytes", ...read.map((one) => `${one.events}/${one.bytes}`)].join(" | "));
if (process.argv[2]) {
  const one = read.find((each) => each.arm === process.argv[2]);
  for (const [name, where] of Object.entries(one.leaked)) console.log(name, JSON.stringify(where));
}

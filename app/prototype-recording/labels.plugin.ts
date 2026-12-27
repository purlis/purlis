// PROTOTYPE for #10723. Throwaway, never merged.
/**
 * Gives every JSX element of purlis's own source whose text is LITERAL an id: `data-fixed="123"`.
 * The id is issued by the compiler and only for text written between the tags in our source, so
 * it can never stand for something a person wrote: an element with one `{expression}` among its
 * children gets none. The recording carries the id; the words stay in `labels.json` of the build.
 *
 * Every file is read when the build starts, in the order of its path, so an id is the same
 * whatever order the files are compiled in.
 */
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import type { Plugin } from "vite";

export type Label = { id: number; text: string; tag: string; file: string; line: number };
type Put = { at: number; id: number };

const SRC = fileURLToPath(new URL("../src/", import.meta.url));

function read(file: string, code: string, next: number): { labels: Label[]; puts: Put[] } {
  const source = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const labels: Label[] = [];
  const puts: Put[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isJsxElement(node)) {
      const open = node.openingElement;
      const text = node.children
        .filter(ts.isJsxText)
        .map((one) => one.text.replace(/\s+/g, " ").trim())
        .filter((one) => one !== "")
        .join(" ");
      const dynamic = node.children.some(
        (one) => ts.isJsxExpression(one) && one.expression !== undefined,
      );
      if (/[a-z]/i.test(text) && !dynamic && open.typeArguments === undefined) {
        const id = next + labels.length;
        const line = source.getLineAndCharacterOfPosition(open.getStart(source)).line + 1;
        labels.push({ id, text, tag: open.tagName.getText(source), file, line });
        puts.push({ at: open.tagName.getEnd(), id });
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(source);
  return { labels, puts };
}

export function allLabels(): { labels: Label[]; puts: Map<string, Put[]> } {
  const labels: Label[] = [];
  const puts = new Map<string, Put[]>();
  const files = (readdirSync(SRC, { recursive: true }) as string[])
    .filter((one) => one.endsWith(".tsx") && !/\.(test|stories|testkit)\.tsx$/.test(one))
    .sort();
  for (const file of files) {
    const found = read(file, readFileSync(SRC + file, "utf8"), labels.length);
    labels.push(...found.labels);
    if (found.puts.length > 0) puts.set(SRC + file, found.puts);
  }
  return { labels, puts };
}

export function fixedLabels(): Plugin {
  const all = allLabels();
  return {
    name: "prototype-fixed-labels",
    enforce: "pre",
    transform(code, id) {
      const puts = all.puts.get(id.split("?")[0]);
      if (puts === undefined) return undefined;
      let out = code;
      for (const put of [...puts].sort((a, b) => b.at - a.at))
        out = `${out.slice(0, put.at)} data-fixed="${put.id}"${out.slice(put.at)}`;
      return { code: out, map: null };
    },
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "labels.json",
        source: JSON.stringify(all.labels),
      });
    },
  };
}

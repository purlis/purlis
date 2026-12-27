// PROTOTYPE for #10723. Throwaway, never merged.
/**
 * Gives every JSX element of purlis's own source whose text is LITERAL an id: `data-fixed="123"`.
 * The id is issued by the compiler and only for text written between the tags in our source, so
 * it can never stand for something a person wrote: an element with one `{expression}` among its
 * children gets none. The recording carries the id; the words stay in `labels.json` of the build.
 */
import ts from "typescript";
import type { Plugin } from "vite";

export const labels: { id: number; text: string; tag: string; file: string; line: number }[] = [];

export function fixedLabels(): Plugin {
  return {
    name: "prototype-fixed-labels",
    enforce: "pre",
    transform(code, id) {
      const file = id.split("?")[0];
      if (!/\/app\/src\/.*\.tsx$/.test(file) || /\.(test|stories|testkit)\.tsx$/.test(file)) return;
      const source = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
      const puts: { at: number; text: string }[] = [];
      const visit = (node: ts.Node) => {
        if (ts.isJsxElement(node)) {
          const open = node.openingElement;
          const literal = node.children.filter(ts.isJsxText).map((one) => one.text.replace(/\s+/g, " ").trim());
          const dynamic = node.children.some((one) => ts.isJsxExpression(one) && one.expression !== undefined);
          const text = literal.filter(Boolean).join(" ").trim();
          const has = open.attributes.properties.some(
            (one) => ts.isJsxAttribute(one) && one.name.getText(source) === "data-fixed",
          );
          if (text !== "" && /[a-z]/i.test(text) && !dynamic && !has) {
            const n = labels.length;
            labels.push({
              id: n, text, tag: open.tagName.getText(source), file: file.split("/app/")[1],
              line: source.getLineAndCharacterOfPosition(open.getStart(source)).line + 1,
            });
            puts.push({ at: open.tagName.getEnd() + (open.typeArguments ? open.typeArguments.end - open.tagName.getEnd() + 1 : 0), text: ` data-fixed="${n}"` });
          }
        }
        ts.forEachChild(node, visit);
      };
      visit(source);
      if (puts.length === 0) return;
      let out = code;
      for (const put of puts.sort((a, b) => b.at - a.at)) out = out.slice(0, put.at) + put.text + out.slice(put.at);
      return { code: out, map: null };
    },
    generateBundle() {
      this.emitFile({ type: "asset", fileName: "labels.json", source: JSON.stringify(labels) });
    },
  };
}

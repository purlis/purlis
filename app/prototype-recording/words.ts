// PROTOTYPE for #10723. Every short literal in our source that names something in the window:
// `label="…"`, `aria-label="…"`, `title: "…"` and the like. What a build would have to give ids
// to, beside the text between tags; here it says how far that would reach.
import { readdirSync, readFileSync } from "node:fs";
import ts from "typescript";

const NAMES = /^(label|title|aria-label|heading|name|shown|said|says|placeholder|textValue|word|headline)$/;

export function namedWords(src: string): Set<string> {
  const found = new Set<string>();
  const files = (readdirSync(src, { recursive: true }) as string[]).filter(
    (one) => /\.tsx?$/.test(one) && !/\.(test|stories|testkit|fixtures?)\.tsx?$/.test(one),
  );
  for (const file of files) {
    const source = ts.createSourceFile(
      file,
      readFileSync(`${src}/${file}`, "utf8"),
      ts.ScriptTarget.Latest,
      true,
      file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
    );
    const take = (node: ts.Node) => {
      if (ts.isStringLiteralLike(node) && /[a-z]/i.test(node.text) && node.text.length <= 48)
        found.add(node.text);
      else if (ts.isConditionalExpression(node)) {
        take(node.whenTrue);
        take(node.whenFalse);
      } else if (ts.isJsxExpression(node) && node.expression !== undefined) take(node.expression);
    };
    const visit = (node: ts.Node) => {
      if (ts.isJsxText(node)) {
        const text = node.text.replace(/\s+/g, " ").trim();
        if (/[a-z]/i.test(text) && text.length <= 48) found.add(text);
      } else if (ts.isJsxAttribute(node) && node.initializer !== undefined) {
        if (NAMES.test(node.name.getText(source))) take(node.initializer);
      } else if (ts.isPropertyAssignment(node) && NAMES.test(node.name.getText(source).replace(/["']/g, "")))
        take(node.initializer);
      else if (ts.isVariableDeclaration(node) && node.initializer !== undefined && /^[A-Z_]+$/.test(node.name.getText(source)))
        take(node.initializer);
      else if (ts.isJsxExpression(node) && node.expression !== undefined && ts.isConditionalExpression(node.expression))
        take(node.expression);
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  return found;
}

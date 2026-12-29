// PROTOTYPE (#10888), throwaway: never merged.
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import type { Plugin } from "vite";

const ID = "virtual:quiet-answers";
const BINDINGS = fileURLToPath(new URL("../src/bindings.ts", import.meta.url));

/**
 * **The quietest valid answer to every command, read off its type in `bindings.ts`**: `null`
 * where it may be null, no rows, no text, zero, the first of a choice. The window asks about a
 * thousand commands; the invented core (`core.ts`) answers the ones that draw something and
 * these answer the rest, so no surface breaks on a missing field.
 */
export function quietAnswers(): Record<string, unknown> {
  const file = ts.createSourceFile("b.ts", readFileSync(BINDINGS, "utf8"), ts.ScriptTarget.Latest, true);
  const types = new Map<string, ts.TypeNode>();
  const out: Record<string, unknown> = {};
  file.forEachChild((n) => {
    if (ts.isTypeAliasDeclaration(n)) types.set(n.name.text, n.type);
  });
  const quiet = (t: ts.TypeNode | undefined, depth = 0): unknown => {
    if (!t || depth > 14) return null;
    if (ts.isParenthesizedTypeNode(t)) return quiet(t.type, depth);
    if (ts.isLiteralTypeNode(t)) {
      const l = t.literal;
      if (l.kind === ts.SyntaxKind.NullKeyword) return null;
      if (l.kind === ts.SyntaxKind.TrueKeyword) return true;
      if (l.kind === ts.SyntaxKind.FalseKeyword) return false;
      return ts.isStringLiteral(l) ? l.text : ts.isNumericLiteral(l) ? Number(l.text) : null;
    }
    if (ts.isArrayTypeNode(t)) return [];
    if (ts.isTupleTypeNode(t)) return t.elements.map((e) => quiet(e as ts.TypeNode, depth + 1));
    if (ts.isMappedTypeNode(t)) return {};
    if (ts.isUnionTypeNode(t)) {
      if (t.types.some((one) => ts.isLiteralTypeNode(one) && one.literal.kind === ts.SyntaxKind.NullKeyword)) return null;
      return quiet(t.types[0], depth + 1);
    }
    if (ts.isIntersectionTypeNode(t))
      return Object.assign({}, ...t.types.map((one) => quiet(one, depth + 1) as object));
    if (ts.isTypeLiteralNode(t)) {
      const made: Record<string, unknown> = {};
      for (const m of t.members)
        if (ts.isPropertySignature(m) && !m.questionToken)
          made[(m.name as ts.Identifier).text] = quiet(m.type, depth + 1);
      return made;
    }
    if (ts.isTypeReferenceNode(t)) {
      const name = t.typeName.getText(file);
      if (name === "Partial" || name === "Record") return {};
      if (name === "Array") return [];
      return quiet(types.get(name), depth + 1);
    }
    switch (t.kind) {
      case ts.SyntaxKind.StringKeyword: return "";
      case ts.SyntaxKind.NumberKeyword: return 0;
      case ts.SyntaxKind.BooleanKeyword: return false;
      default: return null;
    }
  };
  const walk = (n: ts.Node, ok?: ts.TypeNode) => {
    if (ts.isCallExpression(n)) {
      const callee = n.expression.getText(file);
      if (callee === "__TAURI_INVOKE" && ts.isStringLiteral(n.arguments[0]))
        out[n.arguments[0].text] = quiet(ok ?? n.typeArguments?.[0]);
      if (callee === "typedError") {
        n.arguments.forEach((a) => walk(a, n.typeArguments?.[0]));
        return;
      }
    }
    n.forEachChild((c) => walk(c, ok));
  };
  walk(file);
  return out;
}

export function quietAnswersPlugin(): Plugin {
  return {
    name: "prototype-quiet-answers",
    resolveId: (asked) => (asked === ID ? `\0${ID}` : undefined),
    load(id) {
      if (id !== `\0${ID}`) return undefined;
      this.addWatchFile(BINDINGS);
      return `export default ${JSON.stringify(quietAnswers())};\n`;
    },
  };
}

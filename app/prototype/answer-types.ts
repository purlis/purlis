// PROTOTYPE (#10888), throwaway: never merged. What each command answers, so that the type
// checker finds an invented answer of the wrong shape: a wrong one blanks its page.
import type { commands } from "../src/bindings";

type Snake<S extends string> = S extends `${infer H}${infer T}`
  ? `${H extends Lowercase<H> ? H : `_${Lowercase<H>}`}${Snake<T>}`
  : "";
type Said<R> = Awaited<R> extends infer A
  ? A extends { status: "ok"; data: infer D }
    ? D
    : A extends { status: "error" }
      ? never
      : A
  : never;

export type Answers = {
  [K in keyof typeof commands as Snake<K & string>]?: (
    // The window sends what the command takes; the answers read it loosely.
    args: any, // eslint-disable-line @typescript-eslint/no-explicit-any
  ) => (typeof commands)[K] extends (...args: never[]) => infer R ? Said<R> | Promise<Said<R>> : never;
};

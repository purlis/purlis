#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The GitLab rows the forge census runs** (G9b-A, part of #7795): the GitLab twin of
// `forge-census-rest-operations.mjs`. It writes two TSVs the census test reads, each from a
// description it hashes itself:
//
// - `rest`: every method and path under `/api/v4/projects/{id}` in GitLab's REST description
//   (`doc/api/openapi/openapi_v2.yaml` of gitlab-org/gitlab), with its operation id.
// - `graphql`: every field of GraphQL `Project`, and every mutation, from an introspection of
//   gitlab.com's schema, each with the arguments a request must give and whether the field is a
//   leaf. Every mutation, not only those that take a `projectPath`: the proxy refuses a mutation
//   by its name, so the whole list is the whole picture.
//
// The date each input was fetched, in the header, is the input file's modification time.
//
// Only those columns are vendored, not the 2.4 MB and 9 MB descriptions. The input's sha256 must
// be the one the TSV's header pins, or nothing is written. Moving to a newer description is a
// decision of its own: name its sha256 with `--pin`.
//
//   node tools/forge-census-gitlab.mjs rest openapi_v2.yaml [--pin <sha256>] \
//     > crates/purlis-core/tests/fixtures/forge-census/gitlab-rest-operations.tsv.new
//   node tools/forge-census-gitlab.mjs graphql graphql-introspection.json [--pin <sha256>] \
//     > crates/purlis-core/tests/fixtures/forge-census/gitlab-graphql-fields.tsv.new
//
// (Write to a new file first, then move it over: the pin is read from the TSV being replaced.)
// Then bless the census (`FORGE_CENSUS_BLESS=1`, see the fixture folder's README) and read its
// diff.

import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";

const FIXTURES = "../crates/purlis-core/tests/fixtures/forge-census/";
const TSV = {
  rest: fileURLToPath(new URL(`${FIXTURES}gitlab-rest-operations.tsv`, import.meta.url)),
  graphql: fileURLToPath(new URL(`${FIXTURES}gitlab-graphql-fields.tsv`, import.meta.url)),
};
const METHODS = ["get", "head", "post", "put", "patch", "delete"];
const PROJECT = "/api/v4/projects/{id}";
// Three NuGet routes name the project `{project_id}`; they are the project's all the same.
const PROJECT_PREFIXES = [`${PROJECT}/`, "/api/v4/projects/{project_id}/"];

/** The input sha256 a TSV's header pins. */
export function pinned(tsv) {
  const pin = /\(sha256 ([0-9a-f]{64})\)/.exec(tsv);
  if (!pin) throw new Error("the TSV's header pins no sha256");
  return pin[1];
}

function checked(bytes, pin) {
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (sha256 !== pin) {
    throw new Error(
      `the input's sha256 is ${sha256}, not the pinned ${pin}: ` +
        "check where it came from, and pass --pin <sha256> only to move to a newer description on purpose",
    );
  }
  return sha256;
}

/**
 * Every `[method, path, operationId]` of an OpenAPI 2 YAML's `paths:` block. GitLab's file is
 * written by its own generator in one fixed layout, so only that layout is read: a path key at two
 * spaces (`"/path":`, or `? "/path"` then `: method:` for a long one), a method at four, and its
 * `operationId:` at six. Any other line at two or four spaces is refused, not guessed at, and so
 * is a method with no operation id or two.
 */
export function pathOperations(yaml) {
  const lines = yaml.split("\n");
  const start = lines.indexOf("paths:");
  if (start < 0) throw new Error("the description has no paths: block");
  const ops = [];
  let path;
  let op;
  const close = () => {
    if (op && !op[2]) throw new Error(`${op[0]} ${op[1]} has no operationId`);
    op = undefined;
  };
  const open = (method) => {
    close();
    if (!path) throw new Error(`a method ${method} outside a path`);
    if (!METHODS.includes(method)) throw new Error(`${path} has a method ${method} this tool does not read`);
    op = [method.toUpperCase(), path, ""];
    ops.push(op);
  };
  const quoted = (text) => {
    // A double-quoted YAML scalar; of its escapes, only `\\` and `\"` are read.
    const m = /^"((?:[^"\\]|\\["\\])*)"$/.exec(text);
    if (!m) throw new Error(`a path key this tool does not read: ${text}`);
    return m[1].replace(/\\(["\\])/g, "$1");
  };
  for (const line of lines.slice(start + 1)) {
    if (/^\S/.test(line)) break; // The next top-level key ends `paths:`.
    let m;
    if ((m = /^ {2}\? (.*)$/.exec(line))) {
      close();
      path = quoted(m[1]);
    } else if ((m = /^ {2}: ([a-z]+):$/.exec(line))) {
      open(m[1]);
    } else if ((m = /^ {2}("\S.*"):$/.exec(line))) {
      close();
      path = quoted(m[1]);
    } else if (/^ {2}\S/.test(line)) {
      throw new Error(`a line under paths: this tool does not read: ${line}`);
    } else if ((m = /^ {4}([a-z]+):$/.exec(line))) {
      open(m[1]);
    } else if (/^ {4}\S/.test(line)) {
      throw new Error(`a key of ${path} this tool does not read: ${line}`);
    } else if ((m = /^ {6}operationId: (\S+)$/.exec(line))) {
      if (!op || op[2]) throw new Error(`an operationId out of place under ${path}`);
      op[2] = m[1];
    }
  }
  close();
  return ops;
}

/** An input file's modification time as `YYYY-MM-DD`: the day it was fetched. */
export function fetchedOn(file) {
  return statSync(file).mtime.toISOString().slice(0, 10);
}

/**
 * The TSV of `yaml`'s project-scoped operations, fetched on `fetched` (`YYYY-MM-DD`), or an error
 * when it does not hash to `pin`.
 */
export function restOperations(yaml, pin, fetched) {
  const sha256 = checked(yaml, pin);
  const rows = pathOperations(yaml.toString("utf8")).filter(
    ([, path]) => path === PROJECT || PROJECT_PREFIXES.some((p) => path.startsWith(p)),
  );
  const rank = (row) => METHODS.indexOf(row[0].toLowerCase());
  rows.sort((a, b) => (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : rank(a) - rank(b)));
  const out = [
    `# GitLab's REST description, every operation of one project (${PROJECT}): method, path, operationId.`,
    `# From gitlab-org/gitlab master doc/api/openapi/openapi_v2.yaml (sha256 ${sha256}),`,
    `# fetched ${fetched}. GitLab marks this OpenAPI 2.0 file deprecated, and it covers only part`,
    `# of API v4. Its licence is in this folder's README.`,
    `# Written by tools/forge-census-gitlab.mjs rest; never edit by hand.`,
    ...rows.map((r) => r.join("\t")),
  ];
  return out.join("\n") + "\n";
}

/** A type reference's innermost named type, and whether a list wraps it. */
function unwrap(ref) {
  let list = false;
  while (ref.ofType) {
    if (ref.kind === "LIST") list = true;
    ref = ref.ofType;
  }
  return { name: ref.name, list };
}

/**
 * An argument the census must give, as `name:Type`: `Type=VALUE` for an enum (its first value),
 * `{Type}` for an input object, and `[...]` around a list.
 */
function argument(arg, types) {
  const { name, list } = unwrap(arg.type);
  const type = types.get(name);
  if (!type) throw new Error(`the argument ${arg.name} names a type the schema has not: ${name}`);
  let spelt = name;
  if (type.kind === "ENUM") spelt = `${name}=${type.enumValues[0].name}`;
  else if (type.kind === "INPUT_OBJECT") spelt = `{${name}}`;
  return `${arg.name}:${list ? `[${spelt}]` : spelt}`;
}

const required = (arg) => arg.type.kind === "NON_NULL" && arg.defaultValue == null;

/**
 * The TSV of an introspection's `Project` fields and its mutations, fetched on `fetched`
 * (`YYYY-MM-DD`), checked against `pin`.
 */
export function graphqlFields(json, pin, fetched) {
  const sha256 = checked(json, pin);
  const parsed = JSON.parse(json.toString("utf8"));
  const schema = (parsed.data ?? parsed).__schema;
  if (!schema) throw new Error("the introspection has no __schema");
  const types = new Map(schema.types.map((t) => [t.name, t]));
  const leaf = (ref) => (["SCALAR", "ENUM"].includes(types.get(unwrap(ref).name)?.kind) ? "leaf" : "object");

  const project = types.get("Project");
  const mutation = types.get(schema.mutationType?.name);
  if (!project?.fields || !mutation?.fields) throw new Error("the schema has no Project or Mutation fields");

  const fields = project.fields.map((f) => [
    "FIELD",
    `Project.${f.name}`,
    f.args.filter(required).map((a) => argument(a, types)).join(","),
    leaf(f.type),
  ]);
  const mutations = [];
  for (const m of mutation.fields) {
    const input = m.args.find((a) => a.name === "input");
    const inputType = input && types.get(unwrap(input.type).name);
    if (!inputType?.inputFields) throw new Error(`${m.name} takes no input object`);
    if (m.args.some((a) => a.name !== "input")) throw new Error(`${m.name} takes more than its input`);
    const given = inputType.inputFields.filter((f) => required(f) || f.name === "projectPath");
    mutations.push(["MUTATION", m.name, given.map((a) => argument(a, types)).join(","), leaf(m.type)]);
  }
  const byName = (a, b) => (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0);
  const out = [
    "# GitLab's GraphQL schema: every field of Project, and every mutation. Columns: FIELD or",
    "# MUTATION, name, the arguments a request must give (a mutation's: its input's required keys,",
    "# and projectPath where it takes one) as name:Type, Type=FIRST_VALUE for an enum, {Type} for an",
    "# input object, [..] for a list; and leaf or object, what it returns.",
    `# From an introspection of gitlab.com's /api/graphql (sha256 ${sha256}), fetched ${fetched}.`,
    "# Its licence is in this folder's README.",
    "# Written by tools/forge-census-gitlab.mjs graphql; never edit by hand.",
    ...fields.sort(byName).map((r) => r.join("\t")),
    ...mutations.sort(byName).map((r) => r.join("\t")),
  ];
  return out.join("\n") + "\n";
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const at = args.indexOf("--pin");
  const pin = at >= 0 ? args.splice(at, 2)[1] : undefined;
  const [which, input] = args;
  const write = { rest: restOperations, graphql: graphqlFields }[which];
  if (!write || !input || args.length !== 2 || (at >= 0 && !/^[0-9a-f]{64}$/.test(pin ?? ""))) {
    console.error(
      "usage: forge-census-gitlab.mjs rest <openapi_v2.yaml> | graphql <introspection.json> [--pin <sha256>]",
    );
    process.exit(2);
  }
  try {
    const bytes = readFileSync(input);
    process.stdout.write(write(bytes, pin ?? pinned(readFileSync(TSV[which], "utf8")), fetchedOn(input)));
  } catch (e) {
    console.error(`forge-census-gitlab: ${e.message}`);
    process.exit(1);
  }
}

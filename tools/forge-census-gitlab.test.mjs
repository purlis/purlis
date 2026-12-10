// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The GitLab census's rows come only from the descriptions the TSVs pin (G9b-A, part of #7795).
// Run with `node --test tools/`.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { graphqlFields, pathOperations, pinned, restOperations } from "./forge-census-gitlab.mjs";

const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const data = (tsv) => tsv.split("\n").filter((l) => l && !l.startsWith("#"));

// The layout GitLab's generator writes: a long path as a `?` key, an escape in a quoted one.
const YAML = Buffer.from(
  [
    "info:",
    "  title: GitLab API",
    "paths:",
    '  "/api/v4/projects/{id}/merge_requests":',
    "    post:",
    "      summary: Create a merge request",
    "      operationId: postApiV4ProjectsIdMergeRequests",
    "    get:",
    "      parameters:",
    "      - in: path",
    "        name: id",
    "      operationId: getApiV4ProjectsIdMergeRequests",
    '  ? "/api/v4/projects/{id}/packages/conan/v1/conans/{package_name}"',
    "  : get:",
    "      operationId: getConan",
    '  "/api/v4/projects/{project_id}/packages/nuget/v2/FindPackagesById\\\\(\\\\)":',
    "    get:",
    "      operationId: getNuget",
    '  "/api/v4/groups/{id}/issues":',
    "    get:",
    "      operationId: getApiV4GroupsIdIssues",
    '  "/api/v4/projects/{id}":',
    "    get:",
    "      operationId: getApiV4ProjectsId",
    "definitions:",
    "  Thing:",
    "    type: object",
  ].join("\n"),
);

test("a description that hashes to the pin is written as one project's operations, its hash in the header", () => {
  const tsv = restOperations(YAML, sha(YAML), "2026-12-10");
  assert.match(tsv, /fetched 2026-12-10\./);
  assert.match(tsv, new RegExp(`\\(sha256 ${sha(YAML)}\\)`));
  assert.deepEqual(data(tsv), [
    "GET\t/api/v4/projects/{id}\tgetApiV4ProjectsId",
    "GET\t/api/v4/projects/{id}/merge_requests\tgetApiV4ProjectsIdMergeRequests",
    "POST\t/api/v4/projects/{id}/merge_requests\tpostApiV4ProjectsIdMergeRequests",
    "GET\t/api/v4/projects/{id}/packages/conan/v1/conans/{package_name}\tgetConan",
    "GET\t/api/v4/projects/{project_id}/packages/nuget/v2/FindPackagesById\\(\\)\tgetNuget",
  ]);
  assert.equal(pinned(tsv), sha(YAML));
});

test("a description that does not hash to the pin is refused", () => {
  assert.throws(() => restOperations(YAML, "0".repeat(64), "2026-12-10"), /not the pinned 0{64}/);
});

test("a paths: block in a layout the reader does not know is refused, not guessed at", () => {
  const flow = 'paths:\n  "/api/v4/projects/{id}": {get: {operationId: x}}\n';
  assert.throws(() => pathOperations(flow), /does not read/);
  const noId = 'paths:\n  "/api/v4/projects/{id}":\n    get:\n      summary: x\n';
  assert.throws(() => pathOperations(noId), /has no operationId/);
});

const ref = (kind, name, ofType = null) => ({ kind, name, ofType });
const nonNull = (inner) => ({ kind: "NON_NULL", name: null, ofType: inner });
const list = (inner) => ({ kind: "LIST", name: null, ofType: inner });
const arg = (name, type, defaultValue = null) => ({ name, type, defaultValue });

const INTROSPECTION = Buffer.from(
  JSON.stringify({
    data: {
      __schema: {
        mutationType: { name: "Mutation" },
        types: [
          { kind: "SCALAR", name: "String" },
          { kind: "SCALAR", name: "ID" },
          { kind: "SCALAR", name: "Int" },
          { kind: "ENUM", name: "State", enumValues: [{ name: "OPENED" }, { name: "CLOSED" }] },
          { kind: "INPUT_OBJECT", name: "Range", inputFields: [] },
          {
            kind: "OBJECT",
            name: "Project",
            fields: [
              { name: "name", args: [], type: nonNull(ref("SCALAR", "String")) },
              {
                name: "mergeRequest",
                args: [arg("iid", nonNull(ref("SCALAR", "String"))), arg("first", ref("SCALAR", "Int"))],
                type: ref("OBJECT", "MergeRequest"),
              },
              {
                name: "issues",
                args: [
                  arg("state", nonNull(ref("ENUM", "State"))),
                  arg("range", nonNull(ref("INPUT_OBJECT", "Range"))),
                  arg("labels", nonNull(list(nonNull(ref("SCALAR", "String"))))),
                  arg("sort", nonNull(ref("ENUM", "State")), "OPENED"),
                ],
                type: ref("OBJECT", "IssueConnection"),
              },
            ],
          },
          {
            kind: "INPUT_OBJECT",
            name: "MergeRequestAcceptInput",
            inputFields: [
              arg("projectPath", ref("SCALAR", "ID")),
              arg("iid", nonNull(ref("SCALAR", "String"))),
              arg("squash", ref("SCALAR", "Boolean")),
            ],
          },
          { kind: "INPUT_OBJECT", name: "NoteInput", inputFields: [arg("body", nonNull(ref("SCALAR", "String")))] },
          {
            kind: "OBJECT",
            name: "Mutation",
            fields: [
              {
                name: "mergeRequestAccept",
                args: [arg("input", nonNull(ref("INPUT_OBJECT", "MergeRequestAcceptInput")))],
                type: ref("OBJECT", "MergeRequestAcceptPayload"),
              },
              {
                name: "createNote",
                args: [arg("input", nonNull(ref("INPUT_OBJECT", "NoteInput")))],
                type: ref("OBJECT", "CreateNotePayload"),
              },
            ],
          },
        ],
      },
    },
  }),
);

test("an introspection is written as Project's fields and every mutation, a projectPath given where taken", () => {
  const tsv = graphqlFields(INTROSPECTION, sha(INTROSPECTION), "2026-11-30");
  assert.match(tsv, /fetched 2026-11-30\./);
  assert.deepEqual(data(tsv), [
    "FIELD\tProject.issues\tstate:State=OPENED,range:{Range},labels:[String]\tobject",
    "FIELD\tProject.mergeRequest\tiid:String\tobject",
    "FIELD\tProject.name\t\tleaf",
    "MUTATION\tcreateNote\tbody:String\tobject",
    "MUTATION\tmergeRequestAccept\tprojectPath:ID,iid:String\tobject",
  ]);
  assert.equal(pinned(tsv), sha(INTROSPECTION));
  assert.throws(() => graphqlFields(INTROSPECTION, "0".repeat(64), "2026-11-30"), /not the pinned/);
});

test("the vendored TSVs pin the descriptions fetched on 2026-12-10", () => {
  const read = (name) =>
    readFileSync(new URL(`../crates/purlis-core/tests/fixtures/forge-census/${name}`, import.meta.url), "utf8");
  assert.equal(
    pinned(read("gitlab-rest-operations.tsv")),
    "45c27213588728c61a1b088faf0bb7ced6918169b9c722becb22f82a9fb238e6",
  );
  assert.equal(
    pinned(read("gitlab-graphql-fields.tsv")),
    "6621e58c35b4e1b922a307ee321889a5353f91a5dc9d9dcba737b0543f3dd7a8",
  );
});

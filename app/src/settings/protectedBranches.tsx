// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import { commands, type ProtectedBranchRow } from "../bindings";
import type { LiveSetting } from "./groups";
import { Button } from "../ui/button/Button";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "../ui/table/Table";

/**
 * **You › Accounts › Protected branches** (#8747): the branches Protect this branch protected,
 * each from a held push's ask in Asks, and Remove. A protected branch takes changes through pull
 * requests only, and nobody can make it again once it is deleted, so a push that merges it is not
 * charged with the CI files it holds. Remove deletes that GitHub ruleset with the sign-in of the
 * account that made it. Both commands are the window's alone: no chat lists or removes one.
 */

type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; branches: ProtectedBranchRow[] };

/** The key a row is drawn and removed by. */
const keyOf = (one: ProtectedBranchRow) => `${one.host}/${one.repo}#${one.ruleset}`;

export const protectedBranches: LiveSetting = {
  id: "you.accounts.protected",
  label: "Protected branches",
  help: "Branches you protected from a push's ask in Asks. Each takes changes through pull requests only, and nobody can make it again once it is deleted, so a chat's merge of it pushes with no ask. Remove deletes the branch's GitHub ruleset, and merges of it ask again.",
  writes: "this machine",
  useControl: function useProtectedBranches() {
    const [read, setRead] = useState<Read>({ state: "reading" });
    const [refused, setRefused] = useState<string>();
    const [removing, setRemoving] = useState<string>();
    const reread = useCallback(() => {
      void commands
        .protectedBranches()
        .then((said) =>
          setRead(
            said.status === "error"
              ? { state: "trouble", trouble: said.error }
              : Array.isArray(said.data)
                ? { state: "read", branches: said.data }
                : { state: "trouble", trouble: "purlis did not say which branches it protected." },
          ),
        )
        .catch((err: unknown) => setRead({ state: "trouble", trouble: String(err) }));
    }, []);
    useEffect(reread, [reread]);
    const remove = (one: ProtectedBranchRow) => {
      setRefused(undefined);
      setRemoving(keyOf(one));
      void commands
        .unprotectBranch(one.host, one.repo, one.ruleset)
        .then((done) => {
          if (done.status === "error") setRefused(done.error);
        })
        .catch((err: unknown) => setRefused(`purlis could not send it: ${String(err)}`))
        .finally(() => {
          setRemoving(undefined);
          reread();
        });
    };
    return {
      error: refused === undefined ? undefined : [refused],
      control: (ids) => (
        <div role="group" aria-labelledby={ids.labelledBy} aria-describedby={ids.describedBy}>
          {read.state === "reading" && (
            <p className="ui-setting-help ui-text-secondary">Reading…</p>
          )}
          {read.state === "trouble" && (
            <p className="ui-setting-help ui-text-secondary" role="alert">
              {read.trouble}
            </p>
          )}
          {read.state === "read" &&
            (read.branches.length === 0 ? (
              <p className="ui-setting-help ui-text-secondary">
                No branch protected yet. A push's ask in Asks offers Protect this branch where it
                merges a branch no rule protects.
              </p>
            ) : (
              <Table
                className="ui-record-table"
                aria-label="Protected branches"
                aria-describedby={ids.describedBy}
                stacks
              >
                <TableHeader>
                  <TableColumn id="branch" isRowHeader>
                    Branch
                  </TableColumn>
                  <TableColumn id="repo">Repo</TableColumn>
                  <TableColumn id="remove" align="end" hideName>
                    Remove
                  </TableColumn>
                </TableHeader>
                <TableBody>
                  {read.branches.map((one) => (
                    <TableRow key={keyOf(one)} id={keyOf(one)} textValue={one.branch}>
                      <TableCell>{one.branch}</TableCell>
                      <TableCell heading="Repo">
                        <span className="ui-record-where ui-text-meta">
                          {one.host}/{one.repo}
                        </span>
                      </TableCell>
                      <TableCell align="end">
                        <Button
                          size="sm"
                          isDisabled={removing !== undefined}
                          aria-label={`Remove the protection of ${one.branch} in ${one.repo}`}
                          onPress={() => remove(one)}
                        >
                          Remove
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            ))}
        </div>
      ),
    };
  },
};

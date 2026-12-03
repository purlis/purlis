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
 * account that made it. Where the forge refuses, a 404 included (which GitHub also answers a
 * sign-in that may not administer the repo), the branch stays listed, the refusal is said, and
 * the row offers **Forget it here**, which takes it off the list and sends nothing to the forge.
 * Every command is the window's alone: no chat lists, removes or forgets one.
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
    /** Why the last Remove or Forget it here was refused, and of which row. */
    const [refused, setRefused] = useState<{ key: string; said: string }>();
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
    const send = (
      one: ProtectedBranchRow,
      sent: (
        host: string,
        repo: string,
        ruleset: string,
      ) => Promise<{ status: "ok" } | { status: "error"; error: string }>,
    ) => {
      const key = keyOf(one);
      setRefused(undefined);
      setRemoving(key);
      void sent(one.host, one.repo, one.ruleset)
        .then((done) => {
          if (done.status === "error") setRefused({ key, said: done.error });
        })
        .catch((err: unknown) =>
          setRefused({ key, said: `purlis could not send it: ${String(err)}` }),
        )
        .finally(() => {
          setRemoving(undefined);
          reread();
        });
    };
    /** Remove: the ruleset is deleted on the forge, then leaves the list. */
    const remove = (one: ProtectedBranchRow) => send(one, commands.unprotectBranch);
    /**
     * Forget it here, offered only on a row whose Remove was refused: the branch leaves the list,
     * and nothing is sent to the forge.
     */
    const forget = (one: ProtectedBranchRow) => send(one, commands.forgetProtectedBranch);
    return {
      error: refused === undefined ? undefined : [refused.said],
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
                        {refused?.key === keyOf(one) && (
                          <Button
                            size="sm"
                            isDisabled={removing !== undefined}
                            aria-label={`Forget the protection of ${one.branch} in ${one.repo} here`}
                            onPress={() => forget(one)}
                          >
                            Forget it here
                          </Button>
                        )}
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

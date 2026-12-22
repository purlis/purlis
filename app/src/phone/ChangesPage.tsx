// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a chat's branch changed, on a phone** (#9763): its files, then one file's change in the
 * window's own diff, in one column. Read only.
 */
import { lazy, Suspense, useCallback } from "react";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowLabel, RowTrail } from "../ui/list/Row";
import { drawn, type ChangedFile, type Home } from "./home";
import { PhonePage, type Back } from "./Page";
import { Reading } from "./Reading";
import { oneLine } from "./said";

// The window's editor is a chunk of its own: an Inbox that opens no diff loads none of it.
const MergeViewer = lazy(() =>
  import("../editor/LightEditor").then((editor) => ({ default: editor.MergeViewer })),
);

const MARK_SAID: Record<ChangedFile["mark"], string> = {
  added: "Added",
  changed: "Changed",
  deleted: "Deleted",
  renamed: "Renamed",
};

export function ChangesPage({
  chat,
  back,
  changes,
  onFile,
}: {
  chat: string;
  back: Back;
  changes: Home["changes"];
  onFile: (file: ChangedFile) => void;
}) {
  const read = useCallback(() => changes(chat), [changes, chat]);
  return (
    <PhonePage title="What changed" back={back}>
      <Reading read={read} what="list of changes">
        {({ base, files }) =>
          files.length === 0 ? (
            <EmptyState
              variant="panel"
              headline={`Nothing changed compared with ${oneLine(base)}`}
            />
          ) : (
            <>
              <p className="ui-text-secondary">{`Compared with ${oneLine(base)}`}</p>
              <List
                aria-label="Changed files"
                size="touch"
                onAction={(key) => {
                  const file = files.find((one) => one.path === key);
                  if (file !== undefined) onFile(file);
                }}
              >
                {files.map((file) => {
                  const path = oneLine(file.path);
                  const mark = MARK_SAID[file.mark];
                  return (
                    <ListRow key={file.path} id={file.path} textValue={`${path}, ${mark}`}>
                      <RowLabel className="phone-path">{path}</RowLabel>
                      <RowTrail>{mark}</RowTrail>
                    </ListRow>
                  );
                })}
              </List>
            </>
          )
        }
      </Reading>
    </PhonePage>
  );
}

export function FilePage({ file, back }: { file: ChangedFile; back: Back }) {
  const diff = drawn(file.diff);
  const path = oneLine(file.path);
  return (
    <PhonePage title={path} back={back}>
      <p className="ui-text-secondary">
        {file.from === undefined
          ? MARK_SAID[file.mark]
          : `${MARK_SAID[file.mark]} from ${oneLine(file.from)}`}
      </p>
      {diff.kind === "text" ? (
        <Suspense
          fallback={<EmptyState role="status" variant="panel" headline="Opening the file" />}
        >
          <MergeViewer
            path={file.path}
            base={diff.base}
            head={diff.head}
            hunks={diff.hunks}
            label={`What changed in ${path}`}
            oneColumn
          />
        </Suspense>
      ) : (
        <EmptyState
          variant="panel"
          headline={
            diff.kind === "binary"
              ? "This file isn't text, so its change can't be shown"
              : "This file is too large to show"
          }
          body="Open the chat on your computer to look at it."
        />
      )}
    </PhonePage>
  );
}

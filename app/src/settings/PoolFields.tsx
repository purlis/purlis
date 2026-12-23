// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useId, useState } from "react";
import type { PoolRow } from "../bindings";
import {
  lookAtPool,
  renamePool,
  setPoolImage,
  setPoolPrice,
  setPoolWatching,
  useKept,
} from "../pools";
import { Button, ButtonRow } from "../ui/button/Button";
import { TextField } from "../ui/field/Field";
import { PoolGroup } from "./PoolCard";

/**
 * **What setup asked of a pool, changed where the pool is** (#10265): its name, its image, what an
 * hour of it costs and how its browsers are watched. Each group saves the same way: type, press its
 * button, which says it is saving, and a refusal is said under it with what was typed still there.
 */

/** How its browsers are watched where the person set nothing (#3297). */
const DEFAULT_FRAMES = 15;
const DEFAULT_WIDTH = 1280;

type Part = {
  key: string;
  label: string;
  help?: string;
  placeholder?: string;
  columns?: number;
  /** What the pool holds, as the box says it. */
  held: string;
};

/** One group of a pool's fields, with its button. `onSave` answers why it was refused, if it was. */
function Fields({
  pool,
  title,
  about,
  parts,
  save,
  saving,
  disabled = false,
  onSave,
}: {
  pool: string;
  title: string;
  about: string;
  parts: readonly Part[];
  /** The button, and what it says while it saves. */
  save: string;
  saving: string;
  /** Out of reach while the pool's runner is being changed. */
  disabled?: boolean;
  onSave: (typed: Readonly<Record<string, string>>) => Promise<string | undefined>;
}) {
  const said = useId();
  // Kept as the person looks at another tab or pool.
  const [typed, setTyped] = useKept<Readonly<Record<string, string>>>(pool, `fields.${title}`, {});
  const [why, setWhy] = useKept<string | undefined>(pool, `fields.why.${title}`, undefined);
  const [busy, setBusy] = useState(false);
  const now = Object.fromEntries(
    parts.map((part) => [part.key, (typed[part.key] ?? part.held).trim()]),
  );
  const changed = parts.some((part) => now[part.key] !== part.held);
  const off = busy || disabled || !changed;
  const press = async () => {
    setBusy(true);
    setWhy(undefined);
    const refused = await onSave(now);
    setBusy(false);
    setWhy(refused);
    if (refused === undefined) setTyped({});
  };
  return (
    <PoolGroup title={title}>
      <p className="ui-setting-help ui-text-secondary" id={said}>
        {about}
      </p>
      {parts.map((part) => (
        <TextField
          key={part.key}
          label={part.label}
          help={part.help}
          placeholder={part.placeholder}
          columns={part.columns}
          value={typed[part.key] ?? part.held}
          isDisabled={disabled}
          onChange={(to) => {
            setWhy(undefined);
            setTyped({ ...typed, [part.key]: to });
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            if (!off) void press();
          }}
        />
      ))}
      {/* There from the start, so a refusal is heard as it lands. */}
      <div className="ui-setting-error" aria-live="polite" aria-atomic="true">
        {why !== undefined && <p>{why}</p>}
      </div>
      <ButtonRow size="sm">
        <Button
          aria-disabled={off}
          aria-describedby={said}
          onPress={off ? undefined : () => void press()}
        >
          {busy ? saving : save}
        </Button>
      </ButtonRow>
    </PoolGroup>
  );
}

/** **A pool's name** (#10265): every project and workspace that names it follows. */
export function PoolNameField({ pool, changing }: { pool: PoolRow; changing: boolean }) {
  return (
    <Fields
      pool={pool.name}
      title="Name"
      about="Projects and workspaces that use this pool follow its new name. Close the chats running on it first. What you let chats do on it is asked again."
      parts={[{ key: "name", label: "Pool name", held: pool.name, columns: 24 }]}
      save="Rename pool"
      saving="Renaming…"
      disabled={changing}
      onSave={async ({ name = "" }) => {
        const refused = await renamePool(pool.name, name);
        if (refused === undefined) lookAtPool(name);
        return refused;
      }}
    />
  );
}

/** **The image a pool runs, by its digest** (#10265): a team's own, or, left empty, purlis's. */
export function PoolImageField({ pool, changing }: { pool: PoolRow; changing: boolean }) {
  return (
    <Fields
      pool={pool.name}
      title="Your own image"
      about="Leave it empty to run purlis's image, which purlis keeps up to date. purlis never updates your own. New chats start on a new runner, where they ask you to sign in. Chats running now finish on the old one."
      parts={[
        {
          key: "image",
          label: "Image, by its digest",
          placeholder: "registry.example/team/runner@sha256:…",
          held: pool.own_image === true ? pool.image : "",
        },
      ]}
      save="Change image"
      saving="Changing…"
      disabled={changing}
      onSave={({ image = "" }) => setPoolImage(pool.name, image === "" ? null : image)}
    />
  );
}

/** **What an hour of a pool costs** (#3491, #10265): both boxes empty, it declares nothing. */
export function PoolPriceFields({ pool }: { pool: PoolRow }) {
  return (
    <Fields
      pool={pool.name}
      title="Price"
      about="What an hour of this pool's runner costs you. purlis shows money for the pool only while this is set."
      parts={[
        {
          key: "amount",
          label: "Price per hour",
          placeholder: "0.12",
          columns: 10,
          held: pool.price?.amount ?? "",
        },
        {
          key: "currency",
          label: "Currency",
          help: "Its three-letter code.",
          placeholder: "EUR",
          columns: 6,
          held: pool.price?.currency ?? "",
        },
      ]}
      save="Save price"
      saving="Saving…"
      onSave={({ amount = "", currency = "" }) =>
        setPoolPrice(
          pool.name,
          amount === "" && currency === "" ? null : { amount, currency: currency.toUpperCase() },
        )
      }
    />
  );
}

/** A box's whole number, `null` where it is empty, or `undefined` where it holds none. */
function whole(typed: string): number | null | undefined {
  if (typed === "") return null;
  return /^\d{1,6}$/.test(typed) ? Number(typed) : undefined;
}

/** **How a pool's browsers are watched over the link** (#3297, #10265). */
export function PoolWatchingFields({ pool }: { pool: PoolRow }) {
  return (
    <Fields
      pool={pool.name}
      title="Browsers"
      about="How you watch the browsers chats open on this pool. It applies from the next browser. Lower values use less of your connection."
      parts={[
        {
          key: "frames",
          label: "Frames a second",
          help: `1 to 60. Empty is ${DEFAULT_FRAMES}.`,
          placeholder: String(DEFAULT_FRAMES),
          columns: 8,
          held: pool.frames == null ? "" : String(pool.frames),
        },
        {
          key: "width",
          label: "Widest frame, in pixels",
          help: `320 to 3840. Empty is ${DEFAULT_WIDTH}.`,
          placeholder: String(DEFAULT_WIDTH),
          columns: 8,
          held: pool.width == null ? "" : String(pool.width),
        },
      ]}
      save="Save"
      saving="Saving…"
      onSave={async (typed) => {
        const frames = whole(typed.frames ?? "");
        const width = whole(typed.width ?? "");
        if (frames === undefined || width === undefined) return "Type whole numbers, or nothing.";
        return setPoolWatching(pool.name, frames, width);
      }}
    />
  );
}

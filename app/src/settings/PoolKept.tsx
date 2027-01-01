// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a pool keeps, changed in place** (#10265): the fields of a pool's Settings that its setup
 * asks once and that no limit, image or profile covers: what its hour costs, how its browsers are
 * watched, and how its machine is reached. Each saves by itself, says while it saves, and says why
 * under it where it was refused, with what was typed still there.
 */
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
  type Ref,
} from "react";
import { KeyRound } from "lucide-react";
import type {
  ClusterPoolRow,
  PlaneId,
  PoolConnection as Connection,
  PoolMet,
  PoolRow,
  SignInProgram as Asked,
} from "../bindings";
import { Notice } from "../Notice";
import { SignInProgram } from "../poolsetup/SignInProgram";
import { SecretField } from "../SecretField";
import {
  askedSignIn,
  forgetPoolContext,
  meetPoolMachine,
  readPoolConnection,
  setClusterPoolContext,
  setPoolLinkFrames,
  setPoolPrice,
  signInOf,
  trustPoolMachine,
  useKept,
  type SignInOf,
} from "../pools";
import { Button, ButtonRow } from "../ui/button/Button";
import { Fact, Facts } from "../ui/card/Facts";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { CodeBlock } from "../ui/code/CodeBlock";
import { Form, TextField } from "../ui/field/Field";
import { SettingRow } from "./components";
import { PoolGroup } from "./PoolCard";

/** A form's send, done here: the browser's own would load the window anew. */
const here = (send: () => void) => (event: FormEvent) => {
  event.preventDefault();
  send();
};

/** What {@link SavedField} types and keeps. */
type Saved = {
  pool: string;
  /** What the field is kept as while its pool is not shown. */
  part: string;
  label: string;
  /** What is kept now, as the box shows it. */
  value: string;
  help: string;
  placeholder?: string;
  columns?: number;
  numeric?: boolean;
  /** Keeps `typed`, trimmed: why not, or nothing once it is kept. */
  onSave: (typed: string) => Promise<string | undefined>;
};

/**
 * **One value saved as the person leaves it**, or on Enter, as a pool's limits are. Escape puts back
 * what is kept. The window losing the focus mid-typing saves nothing.
 */
function SavedField({
  pool,
  part,
  label,
  value,
  help,
  placeholder,
  columns = 12,
  numeric = false,
  onSave,
}: Saved) {
  const [typed, setTyped] = useKept<string | undefined>(pool, `${part}.typed`, undefined);
  const [why, setWhy] = useKept<string | undefined>(pool, `${part}.why`, undefined);
  // The words last sent and not answered yet, and the save they wait on: one after another.
  const [sent, setSent] = useKept<string | undefined>(pool, `${part}.sent`, undefined);
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const save = () => {
    if (typed === undefined || typed === sent) return;
    if (sent === undefined && typed.trim() === value) {
      setTyped(undefined);
      setWhy(undefined);
      return;
    }
    const mine = typed;
    setSent(mine);
    saves.current = saves.current.then(async () => {
      const refused = await onSave(mine.trim());
      setSent((now) => (now === mine ? undefined : now));
      // Words typed since are not this save's to clear or to refuse.
      let still = false;
      setTyped((now) => {
        still = now === mine;
        return still && refused === undefined ? undefined : now;
      });
      if (still) setWhy(refused);
    });
  };
  return (
    <div className="pool-kept-field">
      <TextField
        label={label}
        value={typed ?? value}
        onChange={(to) => {
          setTyped(to);
          setWhy(undefined);
        }}
        placeholder={placeholder}
        columns={columns}
        inputMode={numeric ? "numeric" : undefined}
        help={help}
        error={why}
        onBlur={(event) => {
          if (document.activeElement !== event.target) save();
        }}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            save();
          } else if (event.key === "Escape" && typed !== undefined) {
            event.preventDefault();
            setTyped(undefined);
            setWhy(undefined);
          }
        }}
      />
      <p className="ui-setting-help ui-text-secondary" role="status">
        {sent === undefined ? "" : "Saving…"}
      </p>
    </div>
  );
}

/** **What an hour of a pool's runner costs** (#3491): Devices adds up its hours with it. */
export function PoolPrice({ pool }: { pool: PoolRow }) {
  const kept = pool.price ?? undefined;
  return (
    <PoolGroup title="Price">
      <SavedField
        pool={pool.name}
        part="price"
        label="Price per hour"
        value={kept === undefined ? "" : `${kept.amount} ${kept.currency}`}
        placeholder="0.12 EUR"
        help="An amount and its currency's three-letter code. Leave it empty if this machine costs nothing by the hour."
        onSave={(typed) => {
          if (typed === "") return setPoolPrice(pool.name, null);
          const [amount = "", currency = "", ...rest] = typed.split(/\s+/);
          return rest.length > 0 || currency === ""
            ? Promise.resolve("Write an amount, then a currency's code, such as 0.12 EUR.")
            : setPoolPrice(pool.name, { amount, currency: currency.toUpperCase() });
        }}
      />
    </PoolGroup>
  );
}

/** A whole number as typed; `null` for an empty box, and nothing where it is neither. */
const whole = (typed: string): number | null | undefined =>
  typed === "" ? null : /^\d{1,9}$/.test(typed) ? Number(typed) : undefined;

/** **How a pool's browsers are watched over the link** (#3297): from the next one opened there. */
export function PoolBrowsers({
  pool,
  defaults,
}: {
  pool: PoolRow;
  defaults: { frames: number | undefined; width: number | undefined };
}) {
  const frames = pool.frames ?? defaults.frames;
  const width = pool.width ?? defaults.width;
  const own = (value: number | undefined, normal: number | undefined) =>
    value === undefined || value === normal ? null : value;
  const save = (typed: string, change: (to: number | null) => Promise<string | undefined>) => {
    const to = whole(typed);
    return to === undefined
      ? Promise.resolve("Write a whole number, or leave it empty for the default.")
      : change(to);
  };
  const shown = (value: number | undefined, normal: number | undefined) =>
    own(value, normal) === null ? "" : String(value);
  return (
    <PoolGroup title="Browsers on this pool">
      <p className="ui-setting-help ui-text-secondary">
        How you see a browser that runs there. Lower values use less of your connection. A change
        applies to the next browser opened there.
      </p>
      <SavedField
        pool={pool.name}
        part="frames"
        label="Frames a second, at most"
        value={shown(frames, defaults.frames)}
        placeholder={defaults.frames === undefined ? undefined : String(defaults.frames)}
        help="Empty is the default."
        numeric
        columns={8}
        onSave={(typed) => save(typed, (frames) => setPoolLinkFrames(pool.name, { frames }))}
      />
      <SavedField
        pool={pool.name}
        part="width"
        label="Widest picture, in pixels"
        value={shown(width, defaults.width)}
        placeholder={defaults.width === undefined ? undefined : String(defaults.width)}
        help="Empty is the default."
        numeric
        columns={8}
        onSave={(typed) => save(typed, (width) => setPoolLinkFrames(pool.name, { width }))}
      />
    </PoolGroup>
  );
}

/**
 * **How a cluster pool signs in to its cluster** (#10265): the kubeconfig it took its copy from may
 * have changed since, or its context been renamed. Saved only where it reaches the same cluster
 * under the same operator key. Its Pool, namespace and key name its runner, so they are not fields.
 *
 * **The program its context signs in with is asked about here** ({@link SignInProgram}): the pool's
 * own as this opens, and another context's before it is checked.
 */
export function PoolCluster({ pool }: { pool: ClusterPoolRow }) {
  const [file, setFile] = useKept(pool.name, "cluster.kubeconfig", "");
  const [typed, setTyped] = useKept<string | undefined>(pool.name, "cluster.context", undefined);
  const [saving, setSaving] = useKept(pool.name, "cluster.saving", false);
  const [why, setWhy] = useKept<string | undefined>(pool.name, "cluster.why", undefined);
  const [kept, setKept] = useKept(pool.name, "cluster.saved", false);
  const [asked, setAsked] = useState<{ of: SignInOf; asks: Asked }>();
  const contextField = useRef<HTMLInputElement>(null);
  const context = (typed ?? pool.context).trim();
  const readOwn = useCallback(async () => {
    const of: SignInOf = { pool: pool.name, kubeconfig: null, context: pool.context };
    const read = await askedSignIn(of);
    // Why it can't be read is said by Check and save, which reads it too.
    return "asks" in read && read.asks !== undefined ? { of, asks: read.asks } : undefined;
  }, [pool.name, pool.context]);
  useEffect(() => {
    let live = true;
    void readOwn().then((own) => {
      // A question a save asked meanwhile stays.
      if (live) setAsked((was) => (was?.of.pool === null ? was : own));
    });
    return () => {
      live = false;
    };
  }, [readOwn]);
  const save = async () => {
    if (saving || context === "") return;
    setSaving(true);
    setWhy(undefined);
    setKept(false);
    const of = signInOf(file, context);
    const read = await askedSignIn(of);
    if ("asks" in read && read.asks !== undefined) {
      setSaving(false);
      setAsked({ of, asks: read.asks });
      return;
    }
    const refused =
      "trouble" in read
        ? read.trouble
        : await setClusterPoolContext(pool.name, file.trim(), context);
    setSaving(false);
    setWhy(refused);
    if (refused !== undefined) return;
    setAsked(undefined);
    setTyped(undefined);
    setKept(true);
  };
  const answered = async (yes: boolean) => {
    if (asked === undefined) return;
    // The pool's own is answered for once it is kept; another context is what was being saved.
    if (asked.of.pool !== null) {
      setAsked(await readOwn());
      return;
    }
    if (yes) {
      setAsked(undefined);
      await save();
      return;
    }
    const read = await askedSignIn(asked.of);
    if ("asks" in read)
      setAsked(read.asks === undefined ? undefined : { of: asked.of, asks: read.asks });
  };
  return (
    <PoolGroup title="Connection">
      <p className="ui-setting-help ui-text-secondary">
        {`The pool keeps its own copy of the context. Save again after your kubeconfig changes. Its runner is claimed from ${pool.pool} in namespace ${pool.namespace}: for another, set up a new pool.`}
      </p>
      {asked !== undefined && (
        <SignInProgram
          inline
          asks={asked.asks}
          of={asked.of}
          onAnswered={answered}
          onAnother={() => {
            setAsked(undefined);
            contextField.current?.focus();
          }}
        />
      )}
      <Form className="pool-kept-form" onSubmit={here(() => void save())}>
        <TextField
          label="Kubeconfig"
          value={file}
          isReadOnly={saving}
          onChange={(to) => {
            setFile(to);
            setKept(false);
          }}
          placeholder="~/.kube/config"
          help="The file to take the context from. Empty is kubectl's own."
        />
        <TextField
          ref={contextField}
          label="Context"
          value={typed ?? pool.context}
          isReadOnly={saving}
          onChange={(to) => {
            setTyped(to);
            setKept(false);
          }}
        />
        <ButtonRow size="sm">
          <Button
            type="submit"
            isDisabled={context === ""}
            pending={saving}
            pendingSays="Checking…"
          >
            Check and save
          </Button>
        </ButtonRow>
      </Form>
      {why !== undefined && (
        <Notice
          cause={`pool-context-refused:${pool.name}`}
          tone="trouble"
          fixes={[{ label: "Check again", onPress: () => void save(), busy: saving }]}
          onDismiss={() => setWhy(undefined)}
        >
          {`Nothing changed for pool ${pool.name}: ${why}`}
        </Notice>
      )}
      <p className="ui-setting-help ui-text-secondary" role="status">
        {kept ? "Saved. It reaches the same cluster." : ""}
      </p>
    </PoolGroup>
  );
}

const overTls = (route: string) => route.trim().startsWith("tcp://");

/** An `ssh://` address where only a machine's name was typed. */
const routed = (typed: string) => {
  const route = typed.trim();
  return route === "" || route.includes("://") ? route : `ssh://${route}`;
};

/**
 * **How a pool's other machine is reached** (#10265, ADR 0123): its address and what signs in
 * there. **Nothing changes until the person has checked the machine**: Check this machine reads the
 * key it shows, or its certificate's authority, and Trust this machine keeps the address with
 * it. The same two presses trust a machine again whose key changed (#6270), with nothing typed.
 */
export function PoolConnection({
  pool,
  host,
  plane,
  native = false,
  children,
}: {
  pool: string;
  /** The machine it is reached at now. */
  host: string;
  /** Whose vaults can hold a certificate's key, and whose window asks. */
  plane: PlaneId | undefined;
  /** It runs chats without Docker (#10266): over SSH alone, and always the same machine. */
  native?: boolean;
  children?: ReactNode;
}) {
  const [read, setRead] = useState<{ is?: Connection; trouble?: string }>({});
  const [typed, setTyped] = useKept<Connection | undefined>(pool, "connection.typed", undefined);
  // Kept with the pool, so an answer that comes while another tab or pool is shown is there after.
  const [checkedIn, setCheckedIn] = useKept<{ plane: PlaneId; met: PoolMet } | undefined>(
    pool,
    "connection.met",
    undefined,
  );
  // A vault entry is the project's in front: what was checked in one is checked again in another.
  const met = checkedIn !== undefined && checkedIn.plane === plane ? checkedIn.met : undefined;
  const [runs, setRuns] = useKept<"meeting" | "trusting" | undefined>(
    pool,
    "connection.runs",
    undefined,
  );
  const [why, setWhy] = useKept<string | undefined>(pool, "connection.why", undefined);
  const [kept, setKept] = useKept(pool, "connection.saved", false);
  const busy = runs !== undefined;
  const keyIn = useId();
  const reads = useRef(0);
  const reread = useCallback(() => {
    const mine = ++reads.current;
    void readPoolConnection(pool).then((said) => {
      if (mine === reads.current) setRead(said);
    });
  }, [pool]);
  useEffect(() => {
    reread();
    // An answer that comes after is of the pool shown before.
    const asked = reads;
    return () => {
      asked.current++;
    };
    // Read again once a change of it is kept.
  }, [reread, kept]);
  const checked = useRef<HTMLDivElement>(null);
  const shownBefore = useRef(met);
  // What the machine showed is what to look at next, and where the way on is (WCAG 2.4.3).
  useEffect(() => {
    if (met === shownBefore.current) return;
    shownBefore.current = met;
    if (met !== undefined && met.state !== "not_met") checked.current?.focus();
  }, [met]);

  if (read.trouble !== undefined)
    return (
      <PoolGroup title="Connection">
        <Notice
          cause={`pool-connection-unread:${pool}`}
          tone="trouble"
          fixes={[{ label: "Read again", onPress: reread }]}
        >
          {`purlis couldn't read how pool ${pool} is reached: ${read.trouble}`}
        </Notice>
      </PoolGroup>
    );
  if (read.is === undefined)
    return (
      <PoolGroup title="Connection">
        <p className="ui-setting-help ui-text-secondary" role="status">
          Reading…
        </p>
      </PoolGroup>
    );
  const to = typed ?? read.is;
  const set = (change: Partial<Connection>) => {
    // What the machine is being asked about stays what the fields say.
    if (busy) return;
    setTyped({ ...to, ...change });
    // A key checked for one address is checked again for another.
    setCheckedIn(undefined);
    setWhy(undefined);
    setKept(false);
  };
  const wanted = { ...to, route: routed(to.route) };
  const context = read.is.context;
  const forget = () => {
    if (busy) return;
    setWhy(undefined);
    return forgetPoolContext(pool).then((refused) => {
      if (refused === undefined) reread();
      else setWhy(refused);
    });
  };
  const tls = !native && overTls(to.route);
  const inVault = to.key_vault !== null;
  const meet = () => {
    if (plane === undefined || busy) return;
    setRuns("meeting");
    setCheckedIn(undefined);
    setWhy(undefined);
    setKept(false);
    void meetPoolMachine(plane, pool, wanted)
      .then((said) => {
        if (said.status === "error") setWhy(said.error);
        else if (said.data.state === "not_met") setWhy(said.data.why);
        else setCheckedIn({ plane, met: said.data });
      })
      .finally(() => setRuns(undefined));
  };
  const trust = (fingerprint: string) => {
    if (plane === undefined || busy) return;
    setRuns("trusting");
    setWhy(undefined);
    void trustPoolMachine(plane, pool, wanted, fingerprint)
      .then((refused) => {
        if (refused !== undefined) {
          setWhy(refused);
          return;
        }
        setCheckedIn(undefined);
        setTyped(undefined);
        setKept(true);
      })
      .finally(() => setRuns(undefined));
  };
  return (
    <PoolGroup title="Connection">
      <p className="ui-setting-help ui-text-secondary">
        {native
          ? "Nothing changes until you check the machine and trust it. It has to be the same machine: to run chats on another one, add it as a new pool."
          : `Nothing changes until you check the machine and trust it. On another machine than ${host}, the pool needs a new runner: its old one stays on ${host}.`}
      </p>
      <Form className="pool-kept-form" onSubmit={here(meet)}>
        <TextField
          label="The machine's address"
          value={to.route}
          isReadOnly={busy}
          onChange={(route) => set({ route })}
          placeholder="ssh://me@build-box"
          help={
            native
              ? "The machine you sign in to over SSH."
              : "ssh:// for a machine you sign in to over SSH, tcp:// for Docker over TLS."
          }
        />
        {tls ? (
          <>
            <TextField
              label="Authority (CA) file"
              value={to.ca ?? ""}
              isReadOnly={busy}
              onChange={(ca) => set({ ca })}
              placeholder="~/.docker/ca.pem"
            />
            <TextField
              label="Certificate"
              value={to.cert ?? ""}
              isReadOnly={busy}
              onChange={(cert) => set({ cert })}
              placeholder="~/.docker/cert.pem"
            />
            <p id={keyIn} className="ui-setting-help ui-text-secondary">
              Where is the key?
            </p>
            <RadioGroup
              aria-labelledby={keyIn}
              value={inVault ? "vault" : "file"}
              onChange={(where) =>
                set(
                  where === "vault"
                    ? { key: null, key_vault: "", key_name: "" }
                    : { key: "", key_vault: null, key_name: null },
                )
              }
            >
              <Radio value="file">In a file</Radio>
              <Radio value="vault">In a vault entry</Radio>
            </RadioGroup>
            {inVault && plane !== undefined ? (
              <SettingRow
                label="Vault entry"
                grouped
                control={(ids) => (
                  <SecretField
                    ids={ids}
                    plane={plane}
                    required
                    picked={
                      to.key_vault && to.key_name
                        ? { vault: to.key_vault, key: to.key_name }
                        : undefined
                    }
                    onPick={(one) => set({ key_vault: one?.vault ?? "", key_name: one?.key ?? "" })}
                  />
                )}
              />
            ) : inVault ? null : (
              <TextField
                label="Key"
                value={to.key ?? ""}
                isReadOnly={busy}
                onChange={(key) => set({ key })}
                placeholder="~/.docker/key.pem"
              />
            )}
          </>
        ) : (
          <TextField
            label="Key file"
            value={to.identity ?? ""}
            isReadOnly={busy}
            onChange={(identity) => set({ identity: identity === "" ? null : identity })}
            help="Leave it empty to sign in with your own SSH agent."
          />
        )}
        {met === undefined && (
          <ButtonRow size="sm">
            <Button
              type="submit"
              isDisabled={plane === undefined || wanted.route === ""}
              pending={runs === "meeting"}
              pendingSays="Checking…"
              unavailable={busy}
            >
              Check this machine
            </Button>
            {typed !== undefined && (
              <Button
                variant="ghost"
                unavailable={busy}
                onPress={() => {
                  setTyped(undefined);
                  setWhy(undefined);
                }}
              >
                Put back
              </Button>
            )}
          </ButtonRow>
        )}
      </Form>
      {plane === undefined && (
        <p className="ui-setting-help ui-text-secondary">
          Open a project to check the machine and change this.
        </p>
      )}
      {met !== undefined && met.state !== "not_met" && (
        <Shown
          ref={checked}
          met={met}
          address={wanted.route}
          trusting={runs === "trusting"}
          onTrust={trust}
          onNotIt={() => setCheckedIn(undefined)}
        />
      )}
      {why !== undefined && (
        <Notice
          cause={`pool-connection-refused:${pool}`}
          tone="trouble"
          fixes={[{ label: "Check again", onPress: meet, busy: runs !== undefined }]}
          onDismiss={() => setWhy(undefined)}
        >
          {`Nothing changed for pool ${pool}: ${why}`}
        </Notice>
      )}
      <p className="ui-setting-help ui-text-secondary" role="status">
        {runs === "trusting"
          ? native
            ? "Checking that this pool's purlis answers there."
            : "Checking Docker there. It can take a few minutes where the runner image isn't there yet."
          : kept
            ? "Saved. purlis reaches the pool there from now on."
            : ""}
      </p>
      {context !== null && (
        <>
          <p className="ui-setting-help ui-text-secondary">
            {`This address was read from your Docker context ${context}. purlis pool doctor says when that context points somewhere else.`}
          </p>
          <ButtonRow size="sm">
            <Button unavailable={busy} onPress={forget}>
              {`Stop comparing with ${context}`}
            </Button>
          </ButtonRow>
        </>
      )}
      {children}
    </PoolGroup>
  );
}

/** **What the machine showed**, to compare before it is trusted. */
function Shown({
  ref,
  met,
  address,
  trusting,
  onTrust,
  onNotIt,
}: {
  ref: Ref<HTMLDivElement>;
  met: Exclude<PoolMet, { state: "not_met" }>;
  address: string;
  trusting: boolean;
  onTrust: (fingerprint: string) => void;
  onNotIt: () => void;
}) {
  const heading = useId();
  return (
    <div
      ref={ref}
      role="group"
      tabIndex={-1}
      aria-labelledby={heading}
      className="pool-kept-form pool-kept-met"
    >
      <h5 id={heading} className="ui-text-heading">
        Check it&apos;s the right machine
      </h5>
      {met.state === "key" ? (
        <>
          <p className="ui-setting-help ui-text-secondary">
            {met.known === true
              ? "Your own SSH knows this key for that machine."
              : met.revoked
                ? "Your own SSH marks this key as revoked for that machine. Don't trust it unless you know why it was revoked: something else may be answering in its place."
                : met.known_by_another_type
                  ? "Your own SSH knows that machine by a key of another type, not by this one. Compare the key with one read on the machine itself before you trust it. It can also mean something else is answering in its place."
                  : met.known === false
                    ? "Your own SSH knows another key for that machine. Trust this one only if you know why it changed."
                    : "Your own SSH hasn't met that machine. Compare the key with one read on the machine itself."}
          </p>
          <CodeBlock
            label={`The key at ${address}, ${met.algorithm}`}
            text={met.fingerprint}
            copy="Copy fingerprint"
          />
        </>
      ) : (
        <>
          <Facts aria-label="The authority">
            <Fact label="Issued to">{met.subject ?? "No name it gives"}</Fact>
            <Fact label="Its file">{met.file}</Fact>
          </Facts>
          <CodeBlock
            label={`The authority at ${address}, SHA-256`}
            text={met.fingerprint}
            copy="Copy fingerprint"
          />
        </>
      )}
      <ButtonRow size="sm">
        <Button
          variant="primary"
          icon={<KeyRound aria-hidden size={16} />}
          pending={trusting}
          pendingSays="Checking…"
          onPress={() => onTrust(met.fingerprint)}
        >
          Trust this machine
        </Button>
        <Button variant="ghost" unavailable={trusting} onPress={onNotIt}>
          This isn&apos;t it
        </Button>
      </ButtonRow>
    </div>
  );
}

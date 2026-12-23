// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings › Pools as a list and a detail** (#10265, the person's pick of variant C on #10240):
 * the pools at the start, each with what it needs in a line, and one pool beside them in tabs. It
 * is laid out here, from the families: what each part says is `pools.tsx`'s.
 *
 * - **The list** ({@link PoolsBeside}) is a navigation of pressable rows, the one shown marked
 *   `aria-current`. Where the page is narrow it stands over the detail.
 * - **The detail** ({@link PoolDetail}) is the pool's name and where it runs, what holds for the
 *   whole pool (`standing`: a Notice that its key changed) over its tabs, so it is in sight on
 *   each, then the chosen tab.
 */
import { useEffect, useId, useRef, type ReactNode } from "react";
import { CircleAlert, CircleArrowUp, CircleCheck, Clock, Loader2 } from "lucide-react";
import { Button } from "../ui/button/Button";
import { CardButton } from "../ui/card/CardButton";
import { PageTabs, type PageTab } from "../ui/tabs/PageTabs";

/** How a pool's line in the list is marked, beside its words. */
export type PoolTone = "ok" | "wait" | "bad" | "run" | "news";

/** What a pool needs, in a few words, and its mark. */
export type PoolState = { tone: PoolTone; says: string };

const MARKS: Record<PoolTone, ReactNode> = {
  ok: <CircleCheck size={16} />,
  wait: <Clock size={16} />,
  bad: <CircleAlert size={16} />,
  run: <Loader2 size={16} className="spinning" />,
  news: <CircleArrowUp size={16} />,
};

/** A pool's tabs. Older runners is there only while it has some to say of. */
export type PoolTabId = "overview" | "settings" | "profiles" | "older";

/** **The pools beside the one shown.** */
export function PoolsBeside({ list, children }: { list: ReactNode; children: ReactNode }) {
  return (
    <div className="pools-room">
      <div className="pools-beside">
        <nav className="pools-list" aria-label="Your pools">
          <ul>{list}</ul>
        </nav>
        {children}
      </div>
    </div>
  );
}

/** **One pool in the list**: its name, described by what it needs. */
export function PoolInList({
  name,
  state,
  current,
  onPick,
}: {
  name: string;
  state: PoolState;
  current: boolean;
  onPick: () => void;
}) {
  return (
    <li>
      <CardButton
        variant="row"
        title={name}
        line={state.says}
        mark={MARKS[state.tone]}
        current={current}
        onPress={onPick}
      />
    </li>
  );
}

/** **One pool**: its name and where it runs, what holds for all of it, and its tabs. */
export function PoolDetail({
  name,
  where,
  actions,
  standing,
  tabs,
  tab,
  onTab,
  landing,
  onLanded,
  children,
}: {
  name: string;
  where: string;
  /** Its setup's button, at the end of its name's line. */
  actions?: ReactNode;
  /** The Notices of the whole pool, over its tabs. */
  standing?: ReactNode;
  tabs: readonly (PageTab & { id: PoolTabId })[];
  tab: PoolTabId;
  onTab: (tab: PoolTabId) => void;
  /** The tab a Notice's button just showed. The button went with its panel, so the keyboard goes
   *  to the tab, which is then heard (WCAG 2.4.3). */
  landing?: PoolTabId | undefined;
  onLanded?: () => void;
  /** The panel of the tab `id`. */
  children: (id: PoolTabId) => ReactNode;
}) {
  const heading = useId();
  // A tab that went (its older runners did) leaves its pool on Overview.
  const shown = tabs.some((one) => one.id === tab) ? tab : "overview";
  const root = useRef<HTMLElement>(null);
  useEffect(() => {
    if (landing === undefined || landing !== shown) return;
    root.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus();
    onLanded?.();
  }, [landing, shown, onLanded]);
  return (
    <section ref={root} className="pool-detail" aria-labelledby={heading}>
      <header className="pool-detail-head">
        <div>
          <h3 id={heading} className="ui-text-title">
            {name}
          </h3>
          <p className="ui-text-secondary">{where}</p>
        </div>
        {actions}
      </header>
      {standing}
      <PageTabs
        label={`Pool ${name}`}
        tabs={tabs}
        selected={shown}
        onSelect={(to) => {
          const next = tabs.find((one) => one.id === to);
          if (next) onTab(next.id);
        }}
      >
        {(id) => <div className="pool-detail-panel">{children(id as PoolTabId)}</div>}
      </PageTabs>
    </section>
  );
}

/** **Pool setup, in the place of a pool's detail** (#10265): its name, Close setup, and the steps.
 *  The keyboard goes to its name as it opens, so it is heard, and it is never a tab. */
export function PoolSetupPane({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  const heading = useId();
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => title.current?.focus(), []);
  return (
    <section className="pool-detail pool-setup-pane" aria-labelledby={heading}>
      <header className="pool-detail-head">
        <h3 id={heading} ref={title} tabIndex={-1} className="ui-text-title">
          Pool setup
        </h3>
        <Button size="sm" onPress={onClose}>
          Close setup
        </Button>
      </header>
      {children}
    </section>
  );
}

/** **One choice under a pool's Settings**, under its heading. */
export function PoolGroup({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="pool-detail-group">
      <h4 className="ui-text-heading">{title}</h4>
      {children}
    </div>
  );
}

/** **Remove, apart from the rest**: what it deletes, and its button, at the end of Settings. */
export function PoolRemoveRow({ says, children }: { says: string; children: ReactNode }) {
  return (
    <div className="pool-detail-remove">
      <p className="ui-text-secondary">{says}</p>
      {children}
    </div>
  );
}

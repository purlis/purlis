// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useContext, useId, useState } from "react";
import type { Offered, PlaneId, Shown } from "./bindings";
import { answerTaken, asksMoved } from "./asks";
import { OTHER_SCOPES, waysOf } from "./AskDecision";
import { FixWay, Notice, type NoticeAction } from "./Notice";
import { NoticeWayGuard } from "./noticeSettle";
import { ButtonRow } from "./ui/button/Button";

/** The asks of a chat's browser its pane draws here, by the path each is answered on, and the
 *  label its Notice is named. */
const DRAWN: Readonly<Partial<Record<Shown["answer"]["via"], string>>> = {
  // What a chat's browser may reach, asked at its first browser call (#2013).
  browser: "Browser",
  // Sites new to the project its browser held back (#2018).
  "browser-sites": "Browser site",
  // A page that needs the person, such as a consent page or a second factor (#2015): Take over
  // takes the browser and opens its view.
  "take-over": "Browser needs you",
};

/**
 * **One ask of a chat's, on its pane, answered by its own buttons**: the core's line and the
 * core's answers, each sent through the path the ask names (`answerTaken`), as the Inbox's
 * Answer sends it. A grant among them waits for the Notice to settle, as every Notice that
 * grants does. A chat's browser asks are drawn so, and its asks on a pool's runner
 * (`PoolAskNotice`).
 *
 * Where an answer says what it covers (`Offered.confirm`, #3409: Always allow of a pool's tool),
 * the answers are drawn as its row in Asks draws them (`waysOf`): the narrowest grant, then
 * **Other scopes…** with the wider ones under the line, then the refusal. That answer asks once
 * more, under the line, before it acts.
 */
export function OneAsk({
  plane,
  ask,
  label,
  onWay,
}: {
  plane: PlaneId;
  ask: Shown;
  label: string;
  onWay?: (answer: string, ask: Shown) => void;
}) {
  const [refused, setRefused] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [scopesOpen, setScopesOpen] = useState(false);
  /** The id of the answer that is asking once more. */
  const [asking, setAsking] = useState<string>();
  const mayAct = useContext(NoticeWayGuard);
  const under = useId();
  const send = (option: Offered) => {
    if (busy) return;
    setBusy(true);
    setRefused(undefined);
    void answerTaken(plane, ask, option.id)
      .then((answer) => {
        if (answer.refused === undefined) onWay?.(option.label, ask);
        else setRefused(answer.refused);
      })
      .finally(() => {
        setBusy(false);
        asksMoved(plane);
      });
  };
  const way = (option: Offered): NoticeAction => {
    const sure = option.confirm != null;
    return {
      label: option.label,
      busy,
      allows: option.allows,
      opens: sure ? { id: under, open: asking === option.id } : undefined,
      onPress: () =>
        sure ? setAsking((was) => (was === option.id ? undefined : option.id)) : send(option),
    };
  };
  const folds = ask.options.some((option) => option.confirm != null);
  const { main, wider, rest } = folds
    ? waysOf(ask.options)
    : { main: undefined, wider: [], rest: ask.options };
  const [first, ...others] = [
    ...(main === undefined ? [] : [way(main)]),
    ...(wider.length === 0
      ? []
      : [
          {
            label: OTHER_SCOPES,
            opens: { id: under, open: scopesOpen },
            onPress: () => {
              setScopesOpen((was) => !was);
              setAsking(undefined);
            },
          },
        ]),
    ...rest.map(way),
  ];
  if (first === undefined) return null;
  const confirming = ask.options.find((option) => option.id === asking);
  return (
    <Notice
      cause={`${ask.ask}:${ask.says}`}
      at="pane"
      tone={refused === undefined ? "news" : "trouble"}
      label={label}
      since={ask.since}
      fixes={[first, ...others]}
      under={
        !scopesOpen && confirming === undefined ? undefined : (
          <div id={under}>
            {scopesOpen && (
              <ButtonRow size="sm" role="group" aria-label="Other scopes">
                {wider.map((option) => (
                  <FixWay key={option.id} fix={way(option)} mayAct={mayAct} />
                ))}
              </ButtonRow>
            )}
            {confirming?.confirm != null && (
              <ButtonRow size="sm" role="group" aria-label={confirming.confirm}>
                <span className="ui-text-strong">{confirming.confirm}</span>
                <FixWay
                  fix={{
                    label: confirming.label,
                    allows: true,
                    busy,
                    onPress: () => send(confirming),
                  }}
                  mayAct={mayAct}
                />
                <FixWay
                  fix={{ label: "Cancel", onPress: () => setAsking(undefined) }}
                  mayAct={always}
                />
              </ButtonRow>
            )}
          </div>
        )
      }
    >
      {ask.says}
      {refused !== undefined && ` ${refused}`}
    </Notice>
  );
}

/** What a way that grants nothing asks of the settle guard: nothing. */
const always = () => true;

/**
 * **What this chat's browser asks the person, on its pane**: what it may reach, the sites new
 * to the project it held back, and a page that waits for the person to take the browser over. The chat waits on the answer, so it is drawn where the person
 * looks at the chat, not only in Asks.
 */
export function BrowserAskNotice({
  plane,
  session,
  asks,
  onWay,
}: {
  plane: PlaneId;
  session: number;
  asks: readonly Shown[];
  onWay?: (answer: string, ask: Shown) => void;
}) {
  return (
    <>
      {asks.map((ask) => {
        const label = DRAWN[ask.answer.via];
        if (ask.session !== session || label === undefined) return null;
        return <OneAsk key={ask.ask} plane={plane} ask={ask} label={label} onWay={onWay} />;
      })}
    </>
  );
}

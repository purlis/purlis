// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { ChatText } from "./ChatText";
import { commands, type PlaneId } from "./bindings";
import { Button } from "./ui/button/Button";
import { Card } from "./ui/card/Card";
import { Form, TextArea, useFormRefusal, type Refused } from "./ui/field/Field";

/** What the form says when it is sent with nothing in it. The core says the same of blanks. */
export const EMPTY_ANSWER = "The answer is empty, so nothing was sent.";

/** What the form shows where the task has no question to answer any more. */
export function noQuestionSaid(task: string): string {
  return `${task} has no question waiting for an answer now.`;
}

/** What follows the reason a question closed while the person was typing an answer to it. */
export const TEXT_IS_KEPT = "What you typed is still in the box, to copy.";

/** The question a form answers: the number the core gave it, and its words. */
type Asked = { number: number; question: string };

/**
 * **The person answers a question a task put to its asking chat** (#1496, V100-46): a small
 * inline form with the question, a text area, Send and Cancel.
 *
 * The task is handed the answer marked as the person's and carries on; the asking chat is told
 * the person answered, and its own answer to that question is refused from then on.
 *
 * **Mounted wherever a task's question is shown**: on the question's line in a chat's Activity
 * tab, and by any other surface that names a task (its row in the Chats list, its tab's menu).
 * A surface that has the question passes its `number` and its words as `question`; one that
 * does not leaves both out, and the form asks the core which question the task is paused on.
 *
 * - **It answers one question, by its number.** The core numbers each question as it is asked.
 *   The number of the question shown goes to the core with the answer, and an answer for a
 *   question the task is no longer paused on is refused there, though the task has asked
 *   another in the very same words. It is never delivered as the answer to another.
 * - **The question is a chat's text** (`ChatText`, #5214, #5213): its own words, over the lines
 *   it wrote them on, in markdown under the safe subset, as the quiz and the Inbox draw it.
 * - **Enter sends, Shift+Enter starts a new line**, as in a chat's own pane. An Enter that only
 *   picks a candidate while composing a character is not a send. **One send is final**: a
 *   question is answered once, and more is said in the task's own tab.
 * - **Empty is refused**, in a sentence, and nothing is asked of the core.
 * - **What the person typed is never lost or cut.** A refusal from the core (the asking chat
 *   answered first, the task has moved on, the text is too long or holds a character purlis
 *   hands to no chat) is shown as the core says it, and the text stays in the box.
 * - **It stays while they type, whatever happens to the question.** Where the question closes
 *   under them (`closed`: the asking chat answered first, or the task reported or ended), the
 *   form says why, keeps their text in the box where it can be selected and copied, and has
 *   nothing left to send.
 */
export function AnswerQuestion(props: AnswerProps & { onCancel: () => void }) {
  const { task, onCancel } = props;
  const answering = useAnswerQuestion(props);
  const { asked, refused, shut, sending, send, ids } = answering;
  if (asked === undefined) return <ReadingTheQuestion />;
  if (asked === null) {
    return (
      <Card className="answer-question" data-testid="answer-question">
        <NoQuestion task={task} refused={refused} />
        <div className="answer-actions">
          <Button size="sm" onPress={onCancel}>
            Close
          </Button>
        </div>
      </Card>
    );
  }
  return (
    <Card className="answer-question">
      <Form
        className="answer-form"
        // The form is what is named and what a test finds: the card only stands it off the line.
        data-testid="answer-question"
        aria-label={`Answer ${task}'s question`}
        onSubmit={(event) => {
          event.preventDefault();
          void send();
        }}
      >
        <AnswerBox answering={answering} />
        <div className="answer-actions">
          <Button size="sm" type="submit" pending={sending} isDisabled={shut !== undefined}>
            Send
          </Button>
          <Button size="sm" onPress={onCancel}>
            {shut === undefined ? "Cancel" : "Close"}
          </Button>
          {shut === undefined && (
            <span className="answer-how" id={`${ids}-how`}>
              {answerHowSaid(task)}
            </span>
          )}
        </div>
      </Form>
    </Card>
  );
}

/** An answer's box and send, held outside its form (#11265). */
export type HeldAnswer = {
  text: string;
  setText: (to: string) => void;
  sending: boolean;
  refused: string | undefined;
  /** The box is being sent, as `sent`. */
  send: (sent: string) => void;
  refuse: (why: string) => void;
  clearRefusal: () => void;
};

/** What a form for a task's question is handed: which task, and the question if it is known. */
export type AnswerProps = {
  plane: PlaneId;
  /** The task's chat, by the app's number for it now. */
  session: number;
  /** The task, by the name the person sees it under. */
  task: string;
  /** The question's number, as the core gave it; left out with `question`, the core is asked. */
  number?: number;
  /** The question's words as the surface shows them. */
  question?: string;
  /** Why the question can no longer be answered, in one sentence, once that is so. */
  closed?: string;
  /** The answer was taken: the surface puts the form away. Handed what was sent. */
  onDone: (sent: string) => void;
  /** What is in the box and where its send stands, where the surface holds them so that they
   *  outlive the form (#11265). */
  held?: HeldAnswer;
  /** Whether the box takes the keyboard once the question is read: a form the person opened
   *  does, and a quiz that arrived by itself never does (#4565). */
  takesFocus?: boolean;
};

/** What the form says under the box, while there is something to send. */
export function answerHowSaid(task: string): string {
  return `${task} is told this is your answer. Enter sends, Shift+Enter starts a new line.`;
}

/**
 * **The answering itself**, for whatever draws the form: the inline form above, and the Answer
 * dialog, whose Send and Cancel are its footer's (`AnswerPanel.tsx`). The rules are
 * {@link AnswerQuestion}'s.
 */
export function useAnswerQuestion({
  plane,
  session,
  number,
  question,
  closed,
  onDone,
  takesFocus = true,
  held,
}: AnswerProps) {
  const given: Asked | undefined =
    number !== undefined && question !== undefined ? { number, question } : undefined;
  /** The question the core says the task is paused on, where the surface gave none. */
  const [read, setRead] = useState<Asked | null>();
  /** The question to answer; `null` where the task asks none, nothing while it is read. */
  const asked = given ?? read;
  const own = useState("");
  const text = held?.text ?? own[0];
  const setText = held?.setText ?? own[1];
  const [ownSending, setSending] = useState(false);
  const sending = held?.sending ?? ownSending;
  /** What this form was told, a question it could not read included. */
  const [ownRefused, setOwnRefused] = useState<string>();
  const refused = held?.refused ?? ownRefused;
  const setRefused = (why: string | undefined) => {
    setOwnRefused(why);
    if (why === undefined) held?.clearRefusal();
  };
  const box = useRef<HTMLTextAreaElement>(null);
  /** The form the box is drawn in, which says a refused send once (#3291): set by the box. */
  const sayTo = useRef<(refused: Refused) => void>(undefined);
  const heardBy = useCallback((say: (refused: Refused) => void) => {
    sayTo.current = say;
  }, []);
  /** A send refused, in the box's error line and, once, by its form. */
  const refuse = (why: string) => {
    setOwnRefused(why);
    held?.refuse(why);
    sayTo.current?.({ fields: [{ name: "Your answer", why }] });
  };
  const ids = useId();

  const has = given !== undefined;
  useEffect(() => {
    if (has) return;
    let left = false;
    void commands
      .taskQuestion(plane, session)
      .then((answer) => {
        if (left) return;
        if (answer.status === "error") {
          setRead(null);
          setOwnRefused(answer.error);
        } else if (answer.data === null) setRead(null);
        else setRead({ number: answer.data.number, question: answer.data.question });
      })
      .catch((err: unknown) => {
        if (left) return;
        setRead(null);
        setOwnRefused(`purlis could not read the question: ${String(err)}`);
      });
    return () => {
      left = true;
    };
  }, [plane, session, has]);

  // The box is where the person types next, once there is a question to answer: where they
  // opened the form, and never where it arrived by itself (#4565).
  const ready = asked !== undefined && asked !== null;
  useEffect(() => {
    if (ready && takesFocus) box.current?.focus();
  }, [ready, takesFocus]);

  // The box is disabled while an answer is on its way, so it loses the keyboard, and a disabled
  // box refuses focus: a refused send gives it back once the box is enabled again.
  const refocus = useRef(false);
  useEffect(() => {
    if (sending || !refocus.current) return;
    refocus.current = false;
    box.current?.focus();
  }, [sending]);

  /* Closed under the person: not while their own send is on its way, whose answer is what
     closes it. */
  const shut = closed !== undefined && !sending ? `${closed} ${TEXT_IS_KEPT}` : undefined;

  const send = async () => {
    if (sending || shut !== undefined || asked === undefined || asked === null) return;
    if (text.trim() === "") {
      refuse(EMPTY_ANSWER);
      box.current?.focus();
      return;
    }
    setSending(true);
    setOwnRefused(undefined);
    held?.send(text);
    const answer = await commands
      .answerTaskQuestion(plane, session, asked.number, asked.question, text, false)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    setSending(false);
    if (answer.status === "error") {
      // Said as the core says it, with what was typed still in the box, which has the keyboard
      // back once it is drawn enabled again.
      refuse(answer.error);
      refocus.current = true;
      return;
    }
    onDone(text);
  };

  return { asked, text, setText, sending, refused, setRefused, shut, send, box, ids, heardBy };
}

/** What {@link useAnswerQuestion} hands what draws the form. */
export type Answering = ReturnType<typeof useAnswerQuestion>;

/** The form while the question is read. */
export function ReadingTheQuestion() {
  return (
    <p className="answer-pending" aria-busy="true">
      Reading the question…
    </p>
  );
}

/** Where the task asks nothing now: the core's refusal, or that it has no question. */
export function NoQuestion({ task, refused }: { task: string; refused?: string }) {
  return (
    <p className="answer-refused" role="alert">
      {refused ?? noQuestionSaid(task)}
    </p>
  );
}

/** The question, the box the answer is typed in, and what is wrong, if anything is. */
export function AnswerBox({ answering }: { answering: Answering }) {
  const { asked, text, setText, sending, refused, setRefused, shut, send, box, ids, heardBy } =
    answering;
  // The form the box is in says the answer's refusal once (#3291).
  const say = useFormRefusal();
  useLayoutEffect(() => heardBy(say), [say, heardBy]);
  if (asked === undefined || asked === null) return null;
  return (
    <>
      <ChatText id={`${ids}-asked`} className="answer-asked" text={asked.question} />
      {/* The last refusal is the field's error, under the box; a question that closed is not
          the answer's fault, and is said on its own line. */}
      <TextArea
        inputRef={box}
        className="answer-text"
        aria-label="Your answer"
        aria-describedby={
          shut === undefined ? `${ids}-asked ${ids}-how` : `${ids}-asked ${ids}-refused`
        }
        error={shut === undefined ? refused : undefined}
        rows={Math.min(Math.max(2, text.split("\n").length), 10)}
        value={text}
        isDisabled={sending}
        // Closed: nothing more is typed, and what was typed can still be selected and copied.
        isReadOnly={shut !== undefined}
        onChange={(to) => {
          setText(to);
          setRefused(undefined);
        }}
        onKeyDown={(event) => {
          // An Enter that picks a candidate while composing a character is the input
          // method's, not a send.
          if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
          if (event.shiftKey || event.altKey) return;
          event.preventDefault();
          void send();
        }}
      />
      {shut !== undefined && (
        <p className="answer-refused" id={`${ids}-refused`} role="alert">
          {shut}
        </p>
      )}
    </>
  );
}

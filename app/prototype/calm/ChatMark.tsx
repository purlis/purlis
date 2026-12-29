// PROTOTYPE (#10913), throwaway: never merged. Stands in for `src/ui/chat-mark/ChatMark` in the
// prototype's build (`swap.plugin.ts`): the app's own mark, with the calm shape drawn in it too.
// `calm.css` shows one or the other, so the look switches without drawing the window again.
import { ChatMark as Today, type ChatMarkProps } from "../../src/ui/chat-mark/ChatMark";
import { Shape } from "./Shape";

export * from "../../src/ui/chat-mark/ChatMark";
export function ChatMark(props: ChatMarkProps) {
  if (props.state == null || props.who === undefined) return <Today {...props} />;
  const state = props.state === "idle" && props.word === "hibernated" ? "hibernated" : props.state;
  return <Today {...props} who={<>{props.who}<Shape state={state} /></>} />;
}

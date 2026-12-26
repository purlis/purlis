// PROTOTYPE (#10705). First: the themes the core would hand the window, and a core that answers
// only what the existing question asks it.
import "../../.storybook/handed";
import { mockIPC } from "@tauri-apps/api/mocks";
import { CRASH_SAMPLE, DRAFT_SAMPLE } from "./content";

mockIPC((cmd) => (cmd === "report_samples" ? { crash: CRASH_SAMPLE, draft: DRAFT_SAMPLE } : null));

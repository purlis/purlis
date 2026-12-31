# PROTOTYPE (#10909), throwaway. Makes the lines of "What is decided" from decided.md, one for one, so that the page can not say
# something else. `python3 -I one/decided-make.py <decided.md>`, from app/prototype. What is not built is marked here, by the words a line has.
import json, re, sys
text = open(sys.argv[1], encoding="utf-8").read()
PROVE = "Not to be seen here: only the app can prove it."
NOT = [("can be given more where purlis", "Ended by a line further down: the time belongs to the agent's program."), ("holds unsaved work", PROVE), ("sandbox on, does not ask", "A scene under Try. " + PROVE), ("A plan grants nothing", PROVE), ("only allows it, as in today's app", "Drawn. " + PROVE),
  ("strict rules hold", PROVE), ("Themes made on Classic", PROVE), ("Custom themes made on Purlis Classic", PROVE), ("A press shows in the next frame", PROVE), ("is added by itself", "Said on the page. " + PROVE),
  ("one row; only rows in sight", "Half: every part listens to the whole state here. For the app."), ("only those in sight are drawn", "Half: the browser skips painting. For the app."), ("Above 100 chats only rows", "Built for Chats only."),
  ("at most two before", "Not built: one at a time, nobody counts to two."), ("Terminal text is laid out once", "For the app."), ("Drawing only what is in sight", "For the app."), ("app holds the 1.5 s", PROVE), ("Six promises more", PROVE), ("three tests stand in today's app", "For the app."),
  ("Work that is nowhere else is named", "Not built yet: the next round."), ("Rules on a first opening", "Not decided."), ("the maintainer makes it", "Not for this page."), ("typed words survive", PROVE), ("Money and tokens", "The numbers here are invented.")]
SHOW = [("One frame, one line", 'at(".w-panes")'), ("One icon for all projects", 'at(".w-project-now")'), ("One line as the head", '''view("left", "chats", '[data-view="chats"] .w-head')'''), ("Side column in two parts", 'view("left", "repos", ".w-side .w-shelf")'),
  ("Icons stand at the end", """at('.w-joined .w-end[data-part="low"]')"""), ("Pane head: name", 'at(".w-pane[data-front] .w-pane-head")'), ("Accent: the workspace", 'at(".w-ws[aria-current]")'), ("Selected: the pane", """view("left", "chats", '[data-view="chats"] [aria-current="true"]', '[data-view="chats"] [role="row"]')"""),
  ("Working is the open ring", """view("left", "chats", '[data-view="chats"] .working')"""), ("State marks stand", """view("left", "chats", '[data-view="chats"] .calm-mark')"""), ("Tabs join", 'at(".w-tab[data-on]")'), ("Hand = Asks", 'at(".w-hand")'),
  ("Three views", """() => { work(); openAsks("project"); point('[aria-label="Right views"] .w-end'); }"""), ("The hand hops three times", '() => { work(); put({ hops: q().hops + 1 }); point(".w-hand"); }'), ("The floating line", 'ask("question", ".n-line")'), ("A push takes two", 'ask("ci6", ".n-line")'),
  ("The urgent and the first three", """() => { work(); openAsks("project"); point('[data-view="asks"] .n-asks'); }"""), ("Where nothing changed", '() => { work(); const id = frontOf(get()); if (id && !id.startsWith("page:")) restAs(id, "host-turn"); point(".w-rests"); }'),
  ("Settings: version C", 'inSettings("project.general", ".sf-page .sf-group")'), ("One page, \"Allowed\"", 'inSettings("you.allowed", ".sf-page")'), ("Custom themes", 'inSettings("you.theme", ".r2-themes")')]
def clean(line):
    line = re.sub(r"\*\*M in spirit, m in the words\*\*|\*\*(M|m|m→)\*\*(?=[,. ]|$)", "", line)
    line = re.sub(r"\*\*(.+?)\*\*", r"\1", line).replace("`", "")
    line = re.sub(r"\s*\((turned|narrows|My change|m)\b[^)]*\)?", "", line)
    line = re.sub(r"\s*\((m|M)\)", "", line)
    line = re.sub(r"(?<=[.!?])\s*(, )?(menus|edge|room|how)?\s*\.?\s*$", "", line).strip()
    return re.sub(r"\s+([.,])", r"\1", re.sub(r"\s{2,}", " ", line)).rstrip(", ")
groups, cur = [], None
for raw in text.split("\n"):
    if raw.startswith("## "):
        if raw.startswith("## Ended"): break
        title = re.sub(r"\s*\((all .*)\)|, \d+ \w+(, [\d:]+)?|Answered by the maintainer", lambda m: "Answered by the maintainer" if m.group(0).startswith("Answered") else "", raw[3:]).strip()
        cur = [title.replace(" decided-but-built.md", " a second look").replace(" app-must-prove.md", " what the app must prove"), []]; groups.append(cur)
    elif cur and re.match(r"(- |\d+\. )", raw):
        cur[1].append(clean(re.sub(r"^(- |\d+\. )", "", raw)))
out = open("one/decided.ts", encoding="utf-8").read()
start = out.index("export type Line")
body = ["export type Line = { says: string; show?: () => void; /** What of it is not built, or cannot be seen here. */ not?: string };", "/** Made by one/decided-make.py from decided.md. Never written by hand. */", "export const DECIDED: { title: string; lines: Line[] }[] = ["]
n = marked = 0
for title, lines in groups:
    body.append("  { title: %s, lines: [" % json.dumps(title, ensure_ascii=False))
    for says in lines:
        no = next((why for words, why in NOT if words in says), None); show = next((code for words, code in SHOW if says.startswith(words)), None)
        n += 1; marked += no is not None
        body.append("    { says: %s%s%s }," % (json.dumps(says, ensure_ascii=False), ", not: " + json.dumps(no) if no else "", ", show: " + show if show else ""))
    body.append("  ] },")
body.append("];")
open("one/decided.ts", "w", encoding="utf-8").write(out[:start] + "\n".join(body) + "\n")
print(n, "lines,", marked, "marked")

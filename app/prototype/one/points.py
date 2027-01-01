# PROTOTYPE (#10909), throwaway. Writes ready/points.txt: one line for every taken point. A point is "seen" only where its check passed on this build, read from
# the logs of the round, in their order, the latest verdict of a check counts ("== name" and then PASS or FAIL). Run: python3 -I one/points.py <log...>
import json, os, re, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
passed, failed, now = set(), set(), None
for path in sys.argv[1:]:
    for line in open(path, encoding="utf-8"):
        if line.startswith("== "): now = line[3:].strip()
        elif re.match(r"PASS\b", line) and now: passed.add(now); failed.discard(now)
        elif re.match(r"FAIL\b", line) and now: failed.add(now); passed.discard(now)
S = {}  # seen, by check
def seen(check, *points):
    for one in points: S[one] = check
seen("named", "46.7", "57.4", "57.5", "57.6", "57.7", "57.8", "57.9", "57.10", "57.11")
seen("mislead", "47.1", "47.4", "42.4", "47.5", "47.6", "47.2", "47.3", "252.1", "252.4", "226.2")
seen("jumps", "252.2")
seen("asks52b", "43.6", "43.13", "52.6", "52.9")
seen("asks52", "43.4", "52.1", "52.2", "52.3", "52.4", "52.8")
seen("asks52c", "38.5", "52.5")
seen("asks52b + asks52c", "52.10")
seen("words50", "47.7", "47.9", "47.10", "50.1", "50.3", "50.4", "50.5", "50.6", "50.7", "50.8", "50.9", "60.2")
seen("still55", "55.1", "55.2", "55.3", "55.4", "55.5")
seen("strata 1", "57.1"); seen("strata 2", "57.2"); seen("strata 3", "57.3")
seen("day60", "60.3", "60.4", "60.5", "60.6", "60.7", "60.8", "60.9")
seen("wait61", "61.1", "61.2", "61.4")
seen("house", "238.1", "239.1")
seen("asks59", "59.1", "59.2", "59.4", "59.5", "59.6", "59.8", "59.9", "59.10")
seen("ran", "64.1", "242.3")
seen("signs", *[f"67.{n}" for n in (1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 15, 16)])
seen("after70", "67.13", "240", "245", *[f"70.{n}" for n in range(1, 10)])
HALF = {
    "59.3": "built, no check", "59.7": "built, no check", "59.11": "built, no check; the two scenes (a command with hidden or foreign signs, a sign-in to its end) are missing",
    "67.6": "the Settings pages are drawn by another chat and joined later", "241": "built, no check", "242": "built, no check", "243": "built, no check", "244": "built, no check",
    "252.3": "built (8 px under the two addresses), no check", "37.5": "the steps of a slow push and Stop in Push's place", "38.7": "the files too large to keep, by name, in Versions and Go back",
    "45.3": "columns first, then the split, in one pass", "43.9": "the chat's letter over a pane", "F.12": "Undo under the control at text 24", "41.2": "one left edge for the words of the head",
    "50.2": "struck by 60.2: a remark's own key keeps it and sends nothing; Command-Return on the page still sends", "51.1": "\"Stopped in the middle\" is the headline and the row; the one order for all pages and its walk are missing",
    "52.7": "the kept draft is checked at a choice; \"Draft\" in the row and the first words in Write have no check", "60.1": "checked while chats are stopped (day60); no network, no program, no room and a runner that is gone have no check",
    "238.2": "the new tab is drawn anew by another chat (new-tab.md); here only 60.1 is kept",
    "61.3": "headline, row, tick and doubt are checked (wait61); the words in the Merge question have no check", "63.1": "Repos and Explorer (held63), Chats, Log and Notices for new rows (hands); Search uses the part without a check, and a row that goes from Log or Notices goes at once",
}
NOT = ["47.8", "38.6", "45.6", "226.3", "40.15", "47.11", "226.1"] + [f"51.{n}" for n in range(2, 16)] + ["55.6", "55.7", "55.8"] + [f"56.{n}" for n in range(1, 12)] + [f"61.{n}" for n in range(5, 13)] + [f"63.{n}" for n in range(2, 10)] + [f"70.{n}" for n in range(10, 16)]
NEWER = ["46.4", "46.1", "44.5", "44.4", "44.6", "46.6", "46.8", "46.5", "44.3", "45.5", "45.4", "44.9", "44.10", "44.8", "46.11", "44.11"]
def says(point):
    if point in HALF: return "half " + HALF[point]
    if point in NOT: return "not yet"
    checks = S[point].split(" + ")
    if all(one in passed and one not in failed for one in checks): return "seen " + S[point]
    return "half built; its check " + S[point] + (" did not pass on this build" if any(one in failed for one in checks) else " gave no verdict on this build")
order = lambda one: [int(n) if n.isdigit() else 0 for n in one.split(".")]
points = sorted([*S, *HALF, *NOT], key=order)
assert len(points) == len(set(points)), [one for one in points if points.count(one) > 1]
build = json.load(open(os.path.join(root, "one", "build.json")))["n"]
lines = [f"Build {build}. One line for every taken point. Seen: its check passed on this build. Half: what is missing. Not yet: nothing is built, or nothing shows it.", ""] + [f"{one} {says(one)}" for one in points]
lines += ["", "238.1 is the house, 239.1 the numbers of the three views of Asks, 240 to 245 the remarks of those numbers, 242.3 the question before Merge in the Explorer. 67.14 was refused. Other switches of views, and why they carry no number:",
  "Changes / Terminal: two faces of one chat, nothing to count; the files stand beside it in the head.", "Since you looked / Everything: the line of files under it counts what is shown.", "Log and Notices have no switch of views."]
lines += ["", "Counted under a newer number (points.md): " + ", ".join(NEWER) + "."]
open(os.path.join(root, "ready", "points.txt"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
kinds = [says(one).split(" ")[0] for one in points]
print(len(points), "points:", kinds.count("seen"), "seen,", kinds.count("half"), "half,", kinds.count("not"), "not yet"); print("passed", sorted(passed)); print("failed", sorted(failed))

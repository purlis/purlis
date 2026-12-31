# PROTOTYPE (#10909), throwaway. Puts a look into ready/: the page, its number, and the pictures named. `python3 -I one/ship.py <pictures...>`
import json, os, shutil, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ready = os.path.join(root, "ready"); pictures = os.path.join(ready, "pictures")
os.makedirs(pictures, exist_ok=True)
for one in os.listdir(pictures):
    if one.endswith(".png"): os.remove(os.path.join(pictures, one))
for one in sys.argv[1:]: shutil.copy(one, pictures)
shutil.copy(os.path.join(root, "dist", "one.html"), ready)
build = json.load(open(os.path.join(root, "one", "build.json"))); build["look"] = True
json.dump(build, open(os.path.join(ready, "build.json"), "w"))
print("ready:", build, len(sys.argv) - 1, "pictures")

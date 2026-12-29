// PROTOTYPE (#10905), throwaway: never merged. A picture made larger pixel by pixel, to look at 1x.
//   node prototype/whole/zoom.mjs <in.png> <out.png> [times] [x,y,w,h]
import { readFileSync, writeFileSync } from "node:fs";
import { PNG } from "pngjs";

const [from, to, times = "4", clip] = process.argv.slice(2);
const a = PNG.sync.read(readFileSync(from));
const n = Number(times);
const [x0, y0, w, h] = clip ? clip.split(",").map(Number) : [0, 0, a.width, a.height];
const b = new PNG({ width: w * n, height: h * n });
for (let y = 0; y < h * n; y += 1) for (let x = 0; x < w * n; x += 1) {
  const i = ((y0 + Math.floor(y / n)) * a.width + x0 + Math.floor(x / n)) * 4;
  a.data.copy(b.data, (y * b.width + x) * 4, i, i + 4);
}
writeFileSync(to, PNG.sync.write(b));

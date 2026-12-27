// Makes the pictures of the Earth that the 3D view and the map draw.
//
//     node scene/assets/earth/make.js <folder with the sources>
//
// Sources, all in the public domain:
//   day.jpg               NASA Blue Marble Next Generation, July 2004, with
//                         topography and bathymetry, 5400x2700
//                         (world.topo.bathy.200407.3x5400x2700.jpg)
//   ne_10m_land.geojson   Natural Earth, land, 1:10m
//   ne_10m_lakes.geojson  Natural Earth, lakes, 1:10m
//
// Results, all from 180 W to 180 E and from the north pole to the south pole:
//   land.jpg   4096x2048  the land's color, carried on over the sea, so that a
//                         sharp coast can be drawn between the two pictures
//   sea.jpg    2048x1024  the sea's color, carried on over the land
//   coast.png  8192x4096  how much of each point is land; the coast is where
//                         it is one half
//   coast.bin             the outlines themselves, for what is seen from near;
//                         scene/src/coast.rs says how they are written
//
// Needs ffmpeg on the path. With the word "outlines" after the folder only
// coast.bin is made, which does not need it.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const from = process.argv[2];
const to = __dirname;
const ffmpeg = (args, input) =>
  execFileSync("ffmpeg", ["-v", "error", "-y", ...args], { input, maxBuffer: 2 ** 30 });

/** How much of each point of a picture `W` by `H` is land, 0 to 255. */
function coast(W, H, fine) {
  const [w, h] = [W * fine, H * fine];
  // A row at a time: every edge that crosses a row toggles land from there on.
  const crossings = Array.from({ length: h }, () => []);
  const ring = (points) => {
    for (let i = 1; i < points.length; i++) {
      let [x0, y0] = [((points[i - 1][0] + 180) / 360) * w, ((90 - points[i - 1][1]) / 180) * h];
      let [x1, y1] = [((points[i][0] + 180) / 360) * w, ((90 - points[i][1]) / 180) * h];
      if (y0 > y1) [x0, y0, x1, y1] = [x1, y1, x0, y0];
      for (let row = Math.max(0, Math.ceil(y0 - 0.5)); row < Math.min(h, Math.ceil(y1 - 0.5)); row++) {
        crossings[row].push(x0 + ((row + 0.5 - y0) / (y1 - y0)) * (x1 - x0));
      }
    }
  };
  for (const file of ["ne_10m_land.geojson", "ne_10m_lakes.geojson"]) {
    for (const { geometry } of JSON.parse(fs.readFileSync(path.join(from, file))).features) {
      const shapes = geometry.type === "Polygon" ? [geometry.coordinates] : geometry.coordinates;
      for (const shape of shapes) shape.forEach(ring);
    }
  }
  const sums = new Uint16Array(W * H);
  crossings.forEach((row, y) => {
    row.sort((a, b) => a - b);
    for (let i = 0; i + 1 < row.length; i += 2) {
      const last = Math.min(w, Math.round(row[i + 1]));
      for (let x = Math.max(0, Math.round(row[i])); x < last; x++) {
        sums[Math.floor(y / fine) * W + Math.floor(x / fine)]++;
      }
    }
  });
  // Softened over its neighbors, so the edge between two points lies right.
  const out = Buffer.alloc(W * H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      let sum = 0;
      for (let j = -1; j <= 1; j++) {
        const at = Math.min(H - 1, Math.max(0, y + j)) * W;
        for (let i = -1; i <= 1; i++) sum += sums[at + ((x + i + W) % W)] * (2 - Math.abs(i)) * (2 - Math.abs(j));
      }
      out[y * W + x] = Math.round((sum / 16 / fine ** 2) * 255);
    }
  }
  return out;
}

/** Fills the points of `rgb` with no weight from their nearest ones that have. */
function carryOn(rgb, weight, W, H) {
  if (W < 2 || H < 2) return rgb;
  const [w, h] = [W >> 1, H >> 1];
  const [half, whole] = [new Float32Array(w * h * 3), new Float32Array(w * h)];
  for (let y = 0; y < h * 2; y++) {
    for (let x = 0; x < w * 2; x++) {
      const [a, b] = [y * W + x, (y >> 1) * w + (x >> 1)];
      whole[b] += weight[a];
      for (let c = 0; c < 3; c++) half[b * 3 + c] += rgb[a * 3 + c] * weight[a];
    }
  }
  for (let b = 0; b < w * h; b++) {
    if (whole[b] > 0) for (let c = 0; c < 3; c++) half[b * 3 + c] /= whole[b];
    whole[b] = Math.min(1, whole[b]);
  }
  const below = carryOn(half, whole, w, h);
  const out = new Float32Array(W * H * 3);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const [a, b] = [y * W + x, Math.min(h - 1, y >> 1) * w + Math.min(w - 1, x >> 1)];
      for (let c = 0; c < 3; c++) out[a * 3 + c] = rgb[a * 3 + c] * weight[a] + below[b * 3 + c] * (1 - weight[a]);
    }
  }
  return out;
}

/** The outlines of land, and those of lakes the other way round. */
function outlines() {
  const out = [];
  const put = (n) => {
    // Small numbers of either sign in few bytes, seven bits in each.
    let left = n < 0 ? -2 * n - 1 : 2 * n;
    for (; left > 127; left = Math.floor(left / 128)) out.push((left % 128) + 128);
    out.push(left);
  };
  for (const file of ["ne_10m_land.geojson", "ne_10m_lakes.geojson"]) {
    const lakes = file.includes("lakes");
    for (const { geometry } of JSON.parse(fs.readFileSync(path.join(from, file))).features) {
      const shapes = geometry.type === "Polygon" ? [geometry.coordinates] : geometry.coordinates;
      for (const ring of shapes.flat()) {
        const points = (lakes ? [...ring].reverse() : ring)
          .map((point) => point.map((degrees) => Math.round(degrees * 2000)))
          .filter((point, i, all) => i === 0 || point[0] !== all[i - 1][0] || point[1] !== all[i - 1][1]);
        // Smaller than a point of this grid.
        if (points.length < 4) continue;
        put(points.length);
        let last = [0, 0];
        for (const point of points) {
          put(point[0] - last[0]);
          put(point[1] - last[1]);
          last = point;
        }
      }
    }
  }
  fs.writeFileSync(path.join(to, "coast.bin"), Buffer.from(out));
}
outlines();
if (process.argv[3] === "outlines") process.exit(0);

const [W, H] = [8192, 4096];
const land = coast(W, H, 4);
ffmpeg(["-f", "rawvideo", "-pix_fmt", "gray", "-s", `${W}x${H}`, "-i", "-", "-compression_level", "100", "-pred", "mixed", path.join(to, "coast.png")], land);

/** Writes the colors of one side of the coast, `side` 1 for land, 0 for sea. */
function side(name, w, h, of) {
  const day = ffmpeg(["-i", path.join(from, "day.jpg"), "-vf", `scale=${w}:${h}:flags=area`, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
  const step = W / w;
  const weight = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      // Only points well inside: those at the coast already hold both.
      let sum = 0;
      for (let j = 0; j < step; j++) for (let i = 0; i < step; i++) sum += land[(y * step + j) * W + x * step + i];
      const share = sum / 255 / step ** 2;
      weight[y * w + x] = (of ? share : 1 - share) > 0.97 ? 1 : 0;
    }
  }
  const filled = carryOn(Float32Array.from(day), weight, w, h);
  ffmpeg(["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", `${w}x${h}`, "-i", "-", "-q:v", "2", path.join(to, name)], Buffer.from(Uint8Array.from(filled, Math.round)));
}
side("land.jpg", 4096, 2048, true);
side("sea.jpg", 2048, 1024, false);

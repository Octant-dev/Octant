// Writes glider.glb, the model of the example scene glider.scene.toml: `node glider.js`.
// Nose +z, top +y, right side -x, metres. The parts: Body, with Elevon_L, Elevon_R, Rudder and Nozzle on it.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
const fs = require("fs"), path = require("path");
/** A box from corner to corner, its far end (-z) scaled by `tail`, as flat triangles. */
function box([x0, y0, z0], [x1, y1, z1], nose = [1, 1], tail = [1, 1]) {
  const at = (x, y, z) => { const s = z ? nose : tail; return [(x ? x1 : x0) * s[0], (y ? y1 : y0) * s[1], z ? z1 : z0]; };
  const faces = [[[0,0,1],[1,0,1],[1,1,1],[0,1,1]], [[1,0,0],[0,0,0],[0,1,0],[1,1,0]], [[1,0,1],[1,0,0],[1,1,0],[1,1,1]],
    [[0,0,0],[0,0,1],[0,1,1],[0,1,0]], [[0,1,1],[1,1,1],[1,1,0],[0,1,0]], [[0,0,0],[1,0,0],[1,0,1],[0,0,1]]];
  return faces.flatMap((f) => { const p = f.map((c) => at(...c)); return [[p[0], p[1], p[2]], [p[0], p[2], p[3]]]; });
}
const parts = [
  { name: "Body", material: 0, mesh: [...box([-.25, -.2, -1.5], [.25, .2, 1.5], [.25, .3]), ...box([-1.8, -.03, -1.2], [1.8, .03, .4], [.15, 1])] },
  { name: "Elevon_L", material: 1, at: [1, 0, -1.2], mesh: box([-.7, -.025, -.35], [.7, .025, 0]) },
  { name: "Elevon_R", material: 1, at: [-1, 0, -1.2], mesh: box([-.7, -.025, -.35], [.7, .025, 0]) },
  { name: "Rudder", material: 1, at: [0, .2, -1.1], mesh: box([-.025, 0, -.5], [.025, .7, .1]) },
  { name: "Nozzle", material: 2, at: [0, 0, -1.5], mesh: box([-.12, -.12, -.25], [.12, .12, 0], [.7, .7]) },
];
const bin = [], views = [], accessors = [], meshes = [], nodes = [];
const put = (numbers, type, count) => {
  const bytes = Buffer.from(new Float32Array(numbers).buffer);
  views.push({ buffer: 0, byteOffset: Buffer.concat(bin).length, byteLength: bytes.length }); bin.push(bytes);
  accessors.push({ bufferView: views.length - 1, componentType: 5126, count, type }); return accessors.length - 1;
};
parts.forEach((part, i) => {
  const corners = part.mesh.flat(), n = corners.length;
  const normals = part.mesh.flatMap(([a, b, c]) => {
    const u = b.map((v, k) => v - a[k]), w = c.map((v, k) => v - a[k]);
    const x = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]], l = Math.hypot(...x);
    return [x, x, x].flatMap((v) => v.map((q) => q / l));
  });
  const POSITION = put(corners.flat(), "VEC3", n), NORMAL = put(normals, "VEC3", n);
  const ids = Buffer.from(new Uint16Array(n).map((_, k) => k).buffer);
  views.push({ buffer: 0, byteOffset: Buffer.concat(bin).length, byteLength: ids.length }); bin.push(ids, Buffer.alloc((4 - ids.length % 4) % 4));
  accessors.push({ bufferView: views.length - 1, componentType: 5123, count: n, type: "SCALAR" });
  meshes.push({ primitives: [{ attributes: { POSITION, NORMAL }, indices: accessors.length - 1, material: part.material }] });
  nodes.push({ name: part.name, mesh: i, ...(part.at && { translation: part.at }), ...(i === 0 && { children: [1, 2, 3, 4] }) });
});
const paint = (r, g, b, metal, rough) => ({ pbrMetallicRoughness: { baseColorFactor: [r, g, b, 1], metallicFactor: metal, roughnessFactor: rough } });
const data = Buffer.concat(bin);
let json = JSON.stringify({ asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0] }], nodes, meshes, accessors, bufferViews: views,
  buffers: [{ byteLength: data.length }], materials: [paint(.8, .82, .85, 0, .45), paint(.85, .12, .05, 0, .5), paint(.15, .15, .16, 1, .4)] });
json += " ".repeat((4 - json.length % 4) % 4);
const word = (n) => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
fs.writeFileSync(path.join(__dirname, "glider.glb"), Buffer.concat([Buffer.from("glTF"), word(2), word(28 + json.length + data.length),
  word(json.length), Buffer.from("JSON"), Buffer.from(json), word(data.length), Buffer.from("BIN\0"), data]));

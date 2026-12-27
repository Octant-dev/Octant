// Makes the digits of a TrueType font equally wide by default.
//
// Inter's normal digits have different widths ("1" is the narrowest), so a
// number that changes moves the text after it. The font has a second set of
// digits, all of one width, behind its OpenType feature `tnum`, which egui
// cannot switch on. This points the characters 0 to 9 at that second set.
// Only the character map changes; no outline does. Running it again changes
// nothing.
//
//     node tools/tabular-digits.js app/assets/fonts/Inter-Regular.ttf app/assets/fonts/Inter-Medium.ttf
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
const fs = require("fs");

for (const file of process.argv.slice(2)) {
  const font = fs.readFileSync(file);
  const u16 = (at) => font.readUInt16BE(at);
  const u32 = (at) => font.readUInt32BE(at);

  const tables = {};
  for (let i = 0; i < u16(4); i++) {
    const record = 12 + 16 * i;
    const tag = font.toString("latin1", record, record + 4);
    tables[tag] = { record, at: u32(record + 8), length: u32(record + 12) };
  }

  // The substitutions of `tnum`: from a glyph to its equally wide twin.
  const twin = new Map();
  const gsub = tables.GSUB.at;
  const features = gsub + u16(gsub + 6);
  const lookups = gsub + u16(gsub + 8);
  for (let i = 0; i < u16(features); i++) {
    if (font.toString("latin1", features + 2 + 6 * i, features + 6 + 6 * i) !== "tnum") continue;
    const feature = features + u16(features + 6 + 6 * i);
    for (let k = 0; k < u16(feature + 2); k++) {
      const lookup = lookups + u16(lookups + 2 + 2 * u16(feature + 4 + 2 * k));
      for (let s = 0; s < u16(lookup + 4); s++) {
        const table = lookup + u16(lookup + 6 + 2 * s);
        if (u16(lookup) !== 1 || u16(table) !== 2) throw new Error("a tnum lookup of another kind");
        const coverage = table + u16(table + 2);
        let index = 0;
        const add = (glyph) => twin.set(glyph, u16(table + 6 + 2 * index++));
        for (let c = 0; c < u16(coverage + 2); c++) {
          if (u16(coverage) === 1) {
            add(u16(coverage + 4 + 2 * c));
          } else {
            const range = coverage + 4 + 6 * c;
            for (let glyph = u16(range); glyph <= u16(range + 2); glyph++) add(glyph);
          }
        }
      }
    }
  }

  // The character maps, each once: several records may share a table.
  const cmap = tables.cmap.at;
  const maps = new Set();
  for (let i = 0; i < u16(cmap + 2); i++) maps.add(cmap + u32(cmap + 8 + 8 * i));
  for (const map of maps) {
    if (u16(map) === 4) {
      const segments = u16(map + 6) / 2;
      for (let s = 0; s < segments; s++) {
        const last = u16(map + 14 + 2 * s);
        const first = u16(map + 16 + 2 * segments + 2 * s);
        const offsetAt = map + 16 + 6 * segments + 2 * s;
        for (let char = Math.max(first, 0x30); char <= Math.min(last, 0x39); char++) {
          if (u16(offsetAt) === 0) throw new Error("digits mapped by a delta");
          const slot = offsetAt + u16(offsetAt) + 2 * (char - first);
          font.writeUInt16BE(twin.get(u16(slot)) ?? u16(slot), slot);
        }
      }
    } else if (u16(map) === 12) {
      for (let g = 0; g < u32(map + 12); g++) {
        const group = map + 16 + 12 * g;
        const [first, last, glyph] = [u32(group), u32(group + 4), u32(group + 8)];
        if (first > 0x39 || last < 0x30) continue;
        const wide = twin.get(glyph) ?? glyph;
        for (let k = 0; k <= last - first; k++) {
          if ((twin.get(glyph + k) ?? glyph + k) !== wide + k) throw new Error("a group that would have to be split");
        }
        font.writeUInt32BE(wide, group + 8);
      }
    }
  }

  // The checksums: of the character map, then of the whole file.
  const sum = (at, length) => {
    let total = 0;
    for (let i = 0; i < length; i += 4) {
      let word = 0;
      for (let k = 0; k < 4; k++) word = word * 256 + (at + i + k < font.length ? font[at + i + k] : 0);
      total = (total + word) % 2 ** 32;
    }
    return total;
  };
  font.writeUInt32BE(sum(cmap, tables.cmap.length), tables.cmap.record + 4);
  font.writeUInt32BE(0, tables.head.at + 8);
  font.writeUInt32BE((0xb1b0afba - sum(0, font.length) + 2 ** 32) % 2 ** 32, tables.head.at + 8);
  fs.writeFileSync(file, font);
  console.log(`${file}: digits are equally wide`);
}

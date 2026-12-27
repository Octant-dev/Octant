// Paints the launch vehicle: writes livery-color.svg and livery-orm.svg (occlusion, roughness, metal).
// The picture is 4096 x 2048: x is the distance up the vehicle (70 m), the lower three quarters are the
// core's circumference, the upper quarter a solid booster's. Art is written in metres, x right and y down.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
const fs = require("fs"), out = process.argv[2];
const PX = 4096 / 70, PY = 1536 / 360, ROUND = 2 * Math.PI * 2.7;
const logo = fs.readFileSync(__dirname + "/../../app/assets/logo/octant-logo-black.svg", "utf8").match(/ d="([^"]+)"/)[1];
function paint(orm) {
  // [colour, roughness, metal]
  const ink = (c, r, m = 0) => orm ? `rgb(255,${Math.round(r * 255)},${Math.round(m * 255)})` : c;
  const SILVER = ink("#b4b7ba", .36, .82), WHITE = ink("#e9e9e5", .52), GREY = ink("#75797d", .48, .35), RED = ink("#a80f24", .34),
    DARK = ink("#2b2d30", .6, .2), BLUE = ink("#1d2f5e", .5), LINE = ink("#6b6e71", .7, .3), SOFT = ink("#c9c9c4", .62);
  const band = (from, to, fill, y = 512, h = 1536) => `<rect x="${from * PX}" y="${y}" width="${(to - from) * PX}" height="${h}" fill="${fill}"/>`;
  // Art in metres about a point `up` metres up the vehicle and `angle` degrees round it.
  const art = (up, angle, body, clip = "") => `<g transform="matrix(0 ${-1536 / ROUND} ${-PX} 0 ${up * PX} ${2048 - angle * PY})" ${clip}>${body}</g>`;
  let s = `<svg xmlns="http://www.w3.org/2000/svg" width="4096" height="2048"><defs><filter id="wear" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency=".004 .06" numOctaves="4" seed="7"/><feColorMatrix values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  .9 0 0 0 -.36"/></filter>
<filter id="soot" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency=".02 .012" numOctaves="4" seed="3"/><feColorMatrix values="0 0 0 0 .05  0 0 0 0 .045  0 0 0 0 .04  1.4 0 0 0 -.42"/></filter>
<linearGradient id="fade"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></linearGradient><mask id="low"><rect width="${7 * PX}" height="2048" fill="url(#fade)"/></mask></defs>`;
  s += band(0, 33.1, SILVER) + band(33.1, 34.3, GREY) + band(34.3, 46, WHITE) + band(46, 70, WHITE);
  // Barrel panels: slightly different sheets, their welds and the fastener rows beside them.
  if (!orm) for (let i = 0; i < 13; i++) for (let k = 0; k < 6; k++) s += `<rect x="${(1.4 + i * 2.44) * PX}" y="${512 + k * 256}" width="${2.44 * PX}" height="256" fill="${(i * 7 + k * 5) % 3 ? "#000" : "#fff"}" opacity="${.012 + ((i * 5 + k * 3) % 4) * .012}"/>`;
  // The flame, once on each open side of the core.
  for (const angle of [270, 90]) s += art(20.5, angle, `
    <path d="M2.7 -11.9C-1.2 -10.6 -2.9 -7.6 -2.3 -4.2C-1.8 -1.6 -3.1 .6 -4.1 2.4C-1.4 2 .9 .6 1.9 -1.6C2.8 -3.5 1.6 -5.2 2 -7.2C2.3 -9 3.4 -10.4 2.7 -11.9Z" fill="${RED}"/>
    <path d="M-4.1 3.5C-1.2 3.3 1.6 1.7 3.2 -.6C4 2.6 2.6 5.4 .4 7.2C-1.8 9 -3.4 10.4 -4.1 13.2Z" fill="${RED}"/>
    <path d="M-3.7 -8.2L-2.5 -7.4C-3 -5.4 -2.6 -4 -2.9 -2.6L-3.7 -3.6Z" fill="${GREY}"/>`);
  for (const angle of [270, 90]) {
    // The flag on the upper stage.
    let flag = `<rect x="-1.7" y="-.9" width="3.4" height="1.8" fill="${ink("#f3f3f0", .5)}"/>`;
    for (let i = 0; i < 13; i += 2) flag += `<rect x="-1.7" y="${-.9 + i * 1.8 / 13}" width="3.4" height="${1.8 / 13}" fill="${ink("#b01c2e", .5)}"/>`;
    flag += `<rect x="-1.7" y="-.9" width="1.36" height="${1.8 * 7 / 13}" fill="${BLUE}"/>`;
    for (let r = 0; r < 9; r++) for (let c = r % 2; c < 11; c += 2) flag += `<circle cx="${-1.7 + 1.36 * (c + 1) / 12}" cy="${-.9 + 1.8 * 7 / 13 * (r + 1) / 10}" r=".034" fill="${ink("#fff", .5)}"/>`;
    s += art(38.6, angle, flag);
    // Octant's mark and name on the fairing.
    s += art(55.4, angle, `<g transform="translate(-1.42 -2.2) scale(.0059) translate(-24 -6)"><path d="${logo}" fill="${ink("#121315", .42)}"/></g><text x="0" y="2" font-family="Inter, Segoe UI" font-weight="600" font-size=".86" letter-spacing=".12" text-anchor="middle" fill="${ink("#121315", .42)}">OCTANT</text>`);
  }
  // Joints, fasteners, hatches and small markings.
  for (const x of [1.4, 8.72, 16.04, 18.5, 28.2, 33.1, 34.3, 35.6, 44.6, 46, 52.4, 59]) s += `<rect x="${x * PX - 2}" y="512" width="4" height="1536" fill="${LINE}"/>`;
  for (let i = 0; i < 13; i++) s += `<rect x="${(1.4 + i * 2.44) * PX - .7}" y="512" width="1.4" height="1536" fill="${LINE}" opacity=".55"/>`;
  for (let k = 0; k < 6; k++) s += `<rect x="${1.4 * PX}" y="${512 + k * 256}" width="${31.7 * PX}" height="1.3" fill="${LINE}" opacity=".45"/>`;
  for (const x of [1.6, 8.5, 8.94, 28, 28.4, 33.3, 34.1, 34.5, 45.8, 46.2]) for (let k = 0; k < 192; k++) s += `<circle cx="${x * PX}" cy="${512 + k * 8 + 4}" r="1.5" fill="${LINE}"/>`;
  for (const [x, a, w, h] of [[4, 250, .7, .9], [10, 300, .5, .5], [31.6, 292, .8, .6], [36.6, 240, .6, .6], [44, 300, .5, .4], [48, 235, .9, 1.1], [48, 55, .9, 1.1], [54, 340, .5, .5]]) s += art(x, a, `<rect x="${-w / 2}" y="${-h / 2}" width="${w}" height="${h}" rx=".07" fill="${SOFT}" fill-opacity=".35" stroke="${LINE}" stroke-width=".03"/>`);
  for (const a of [0, 180]) s += `<rect x="${46 * PX}" y="${Math.min(2046, 2048 - a * PY - 2)}" width="${24 * PX}" height="4" fill="${LINE}"/>` ;
  // A solid booster: white, dark nose tip, joints.
  s += band(0, 70, WHITE, 0, 512) + band(1, 1.5, GREY, 0, 512) + band(21.1, 22.2, SOFT, 0, 512);
  for (const x of [1.5, 6.3, 6.5, 11.2, 11.4, 16.1, 16.3, 20]) s += `<rect x="${x * PX - 1.5}" y="0" width="3" height="512" fill="${LINE}"/>`;
  s += band(18.9, 19.15, RED, 0, 512);
  if (!orm) s += `<rect y="512" width="${34 * PX}" height="1536" filter="url(#wear)" opacity=".22"/><g mask="url(#low)" opacity=".6"><rect width="${7 * PX}" height="2048" filter="url(#soot)"/></g>`;
  return s + "</svg>";
}
fs.writeFileSync(out + "/livery-color.svg", paint(false)); fs.writeFileSync(out + "/livery-orm.svg", paint(true));

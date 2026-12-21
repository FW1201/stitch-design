const paths = {
  logo: "M3 19 16 3a3 3 0 0 1 4 4L3 19Zm13-11 2-2M2 22c5-5 9-2 14-3 5-1 5-6 2-7",
  text: "M4 7V4h16v3M12 4v16m-4 0h8",
  thread:
    "M5 4h14M5 20h14M7 4v16M17 4v16M7 10l10-4M7 14l10-4M7 18l10-4m0 2q6-1 5 5",
  layers: "m2 8 10-5 10 5-10 5L2 8Zm0 4 10 5 10-5M2 16l10 5 10-5",
  play: "M6 4v16l13-8Z",
  pause: "M8 4v16M16 4v16",
  line: "M3 16v5h5v-5H3Zm13-13h5v5h-5zM5 16V9h11M19 9v8h-8",
  batch: "M3 4h18v16H3zM3 9h18M3 14h18M9 4v16",
  find: "M17 10a7 7 0 1 1-14 0a7 7 0 1 1 14 0Zm-2 5 6 6",
  out: "M12 16V3m-5 5 5-5 5 5M4 14v6h16v-6",
  check: "m4 12 5 5L20 6",
  arrow: "M4 12h16m-7-7 7 7-7 7",
  x: "M5 5l14 14M5 19 19 5",
  minus: "M5 12h14",
  plus: "M5 12h14M12 5v14",
  fit: "M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6",
  grid: "M3 3h18v18H3zM3 9h18M3 15h18M9 3v18M15 3v18",
  down: "m6 9 6 6 6-6",
  prev: "M5 5v14m14-14L8 12l11 7z",
  next: "M19 5v14M5 5l11 7-11 7z",
  undo: "M3 11h11c7 0 7 9 0 9H9M9 5l-6 6 6 6",
  list: "M9 6h12M9 12h12M9 18h12M3 6h1m-1 6h1m-1 6h1",
  menu: "M3 4h7v7H3zm11 0h7v7h-7zM3 15h7v6H3zm11 0h7v6h-7z",
  left: "m15 5-7 7 7 7",
  right: "m9 5 7 7-7 7",
  panel: "M3 4h18v16H3zM14 4v16",
  edit: "M3 17 16 4l4 4L7 21H3zm10-10 4 4",
  warn: "M12 3 2 21h20ZM12 9v5m0 3v.1",
  reset: "M3 11a9 9 0 1 1 2 7M3 4v7h7",
  pin: "M5 20 18 3q5-1 3 4L5 20zm12-12 1-1",
};
function icon(k) {
  return `<svg aria-hidden="true" viewBox="0 0 24 24" class="icon"><path d="${paths[k]}"/></svg>`;
}
function cloth() {
  let tree = (x, y, k) =>
    `<path transform="translate(${x} ${y})scale(${k})" d="M0 0l-13 30 7-2-14 23 12-4-19 26 22-6v14H5V67l22 6-19-26 12 4L6 28l7 2Z"/>`;
  let { name, height } = current(),
    w = Math.max(
      18,
      Math.min(460, Array.from(name).length * (height * 5.7 + 7)),
    );
  let fills = s.colors
    .map(
      (c, i) =>
        `<pattern id="c${i}" width="3" height="12" patternUnits="userSpaceOnUse" patternTransform="rotate(${[35, 90, -40, 70][i]})"><rect width="3.2" height="12.2" fill="${c}"/><path d="M.55 0v12" stroke="white" stroke-opacity=".33" stroke-width=".85"/><path d="M2.35 0v12" stroke="#20180e" stroke-opacity=".24" stroke-width=".65"/><path d="M0 .25h2" stroke="#20180e" stroke-opacity=".35" stroke-width=".5"/></pattern>`,
    )
    .join("");
  let layers = [
    '<circle cx="368" cy="81" r="47"/><path d="M146 88h65M173 66h57m183 35h39" stroke="url(#c0)" stroke-width="6" stroke-linecap="round"/>',
    '<path d="M104 178 233 92l17 13 52-70 63 77 22-17 112 83Z M212 188h179l-29 8H222zm31 15h109l-15 7h-78z" />',
    '<path d="m99 179 108-78 21 14 75-81-13 62-60 69 80-47 30 10 45-35 120 86H364l-44-24-38 18-65-9-22 15ZM129 188h67l12 7h-64zm254 15h37l-14 7h-42z"/>' +
      tree(126, 115, 0.86) +
      tree(158, 87, 1.26) +
      tree(458, 120, 0.8) +
      tree(483, 95, 1.13) +
      tree(432, 135, 0.61),
    `<text text-anchor="middle" font-family="PingFang TC,Microsoft JhengHei,sans-serif" font-weight="800" font-size="${height * 5.7}" textLength="${w}" lengthAdjust="spacingAndGlyphs" x="300" y="${283 + height * 2.2}" stroke="url(#c3)" stroke-width="1.6">${esc(name)}</text>`,
  ];
  let sel = mode === "A" && tool === "text" && !hidden;
  return `<svg class="art" role="img" aria-label="山峰、夕陽、松林和${esc(name)}刺繡示意" viewBox="0 0 600 360" style="transform:scale(${zoom / 100})"><defs>${fills}
 <filter id="raised" x="-10%" y="-10%" width="120%" height="120%"><feDropShadow dx="0.8" dy="1.4" stdDeviation="1.1" flood-color="#402e15" flood-opacity=".41"/></filter>
 ${layers.map((_, i) => `<clipPath id="cut${i}"><rect class="clip" x="0" y="0" width="600" height="360"/></clipPath>`).join("")}
 </defs>${tool === "play" || mode === "E" ? '<g fill="#595f60" opacity=".16" pointer-events="none">' + layers.join("") + "</g>" : ""}<g filter="url(#raised)">${layers.map((content, i) => `<g clip-path="url(#cut${i})" fill="url(#c${i})" data-act="pick:${i}" class="stitched">${content}</g>`).join("")}</g>
 ${sel ? `<g stroke="var(--accent)" stroke-width="1.2" fill="white" vector-effect="non-scaling-stroke"><rect x="${290 - w / 2}" y="${280 - height * 3.2}" width="${w + 20}" height="${height * 6.3}" fill="none"/>${[-1, 1].map((k) => [-1, 1].map((j) => `<rect x="${296 + j * (w / 2 + 10)}" y="${276 + k * height * 3.15}" width="8" height="8"/>`).join("")).join("")}</g>` : ""}
 ${tool === "line" && !hidden ? `<path d="M115 190 Q300 -99 485 190" stroke="#994419" stroke-dasharray="6 5" stroke-width="2" fill="none"/><g fill="white" stroke="#994419" stroke-width="2"><circle cx="115" cy="190" r="6"/><circle cx="485" cy="190" r="6"/></g><text font-size="15" x="108" y="214">${s.reverse ? "出" : "入"}</text><text font-size="15" x="478" y="214">${s.reverse ? "入" : "出"}</text>` : ""}
 </svg>`;
}

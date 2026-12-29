const $ = (q) => document.querySelector(q),
  esc = (v) =>
    String(v)
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;");
const versions = {
  A: ["專注畫布", "直接點繡樣，編輯所選物件", "適合單件改字，左右工具可收起。"],
  B: ["分步製作", "每次只做一項決定", "從文字到輸出，逐步核對。"],
  C: [
    "批次工作桌",
    "先處理異常，再決定送出範圍",
    "名單、例外與試排並排，不用切換視窗。",
  ],
  D: [
    "配線工藝台",
    "按色段選物件，集中管理針位",
    "從換色順序進入線卡及接線設定。",
  ],
  E: [
    "針序放映室",
    "按針序查看換色與起訖",
    "播放、單步與換色定位集中在時間軸。",
  ],
};
const tools = {
  text: ["text", "文字"],
  thread: ["thread", "配線"],
  line: ["line", "走線"],
  play: ["play", "針序"],
  batch: ["batch", "批次"],
  layers: ["layers", "物件"],
};
const init = () => ({
  colors: ["#e79836", "#358e95", "#184f51", "#244363"],
  pins: [1, 2, 3, 4],
  rows: [
    "山海工坊",
    "林子晴",
    "許晨曦",
    "歐陽若庭",
    "蘇沐雨",
    "陳語安",
    "花蓮海岸巡守小隊",
    "張宇恩",
  ].map((name, i) => ({
    name,
    height: 11,
    code: "MT" + String(i + 1).padStart(4, "0"),
    hold: i === 3,
    on: true,
  })),
  reverse: false,
  trim: 4,
  strict: true,
});
let mode,
  tool,
  s = init(),
  row = 0,
  part = 3,
  hidden = false,
  zoom = 100,
  grid = false,
  undo = [],
  progress = 4000,
  timer,
  filter = false,
  level = "",
  cat = "",
  query = "",
  verified = false;
const current = () => s.rows[row],
  num = (i) => String(i).padStart(2, "0"),
  labels = ["夕陽", "遠山與湖面", "松林與山稜", "繡字"],
  spools = [
    "日光金",
    "湖水綠",
    "松針綠",
    "靛藍",
    "磚紅",
    "淡紫",
    "炭灰",
    "橄欖綠",
  ],
  colors = [...s.colors, "#ae4632", "#9667ae", "#353638", "#737538"];
function btn(
  act,
  label,
  ico = "",
  cls = "",
  title = label.replace(/<[^>]*>/g, " "),
) {
  return `<button type="button" data-act="${act}" class="${cls}" title="${esc(title)}" aria-label="${esc(title)}">${ico ? icon(ico) : ""}${label}</button>`;
}
const ib = (act, ico, title, cls = "") => btn(act, "", ico, "ib " + cls, title);
const dot = (i) => `<i class="dot" style="--c:${s.colors[i]}"></i>`;
const swatches = () =>
  `<div class="swatches">${colors.map((c, i) => `<button class="paint ${s.colors[part] === c ? "chosen" : ""}" style="--c:${c}" title="${spools[i]}" aria-label="${spools[i]}" aria-pressed="${s.colors[part] === c}" data-act="paint:${i}">${s.colors[part] === c ? icon("check") : ""}</button>`).join("")}</div>`;
function error(r) {
  if (!r.name.trim()) return "姓名空白";
  if (r.hold) return "核對原始資料";
  if (Array.from(r.name).length * r.height > 80) return "超過 80 mm";
  return "";
}
const conflict = () => new Set(s.pins).size !== 4;
function bar() {
  return `<header>${btn("gallery", "Stitch Design", "logo", "brand", "總覽五版")}<span class="divider"></span>${btn("switch", mode + "　" + versions[mode][0] + " " + icon("down"), "", "switch", "切換介面")}<span class="project">山海紀念章　/　${current().code}</span><div class="grow"></div>${'<span id="undoSlot">' + (undo.length ? ib("undo", "undo", "復原上次修改") : "") + "</span>"}${btn("map", "找功能", "find", "finder")}${mode === "B" ? "" : btn("review", mode === "C" || tool === "batch" ? "批次預檢" : "檢查與輸出", "out", "primary")}</header>`;
}
function board() {
  return `<section class="board ${grid ? "gridded" : ""}"><div class="topline"><span>${mode === "E" ? "針序模擬" : "繡框"}　100 × 60 mm</span>${mode === "C" ? "" : ib("grid", "grid", "切換格線", grid ? "on" : "")}</div><div class="hoop"><div class="cloth">${cloth()}</div></div><div class="base"><span class="subtle">${mode === "C" ? "第 " + (row + 2) + " 列試排" : mode === "E" ? "示意針序" : "布面預覽"} · ${s.colors.length} 色段</span><div class="zoom">${ib("minus", "minus", "縮小")}${btn("fit", zoom + "%", "", "", "還原比例")}${ib("plus", "plus", "放大")}</div>${["A", "D", "E"].includes(mode) ? ib("focus", hidden ? "panel" : "fit", hidden ? "展開面板" : "專注畫布") : ""}</div></section>`;
}
function list() {
  return labels
    .map(
      (l, i) =>
        `<button class="obj ${i === part ? "active" : ""}" data-act="pick:${i}"><span>${num(i + 1)}</span>${dot(i)}<b>${l}</b><small>針 ${num(s.pins[i])}</small></button>`,
    )
    .join("");
}
function textForm() {
  let r = current();
  return `<label>繡字內容<input id="name" autocomplete="off" maxlength="14" value="${esc(r.name)}"></label><div class="inline"><label for="height">字高</label><b id="mm">${r.height} mm</b></div><input type="range" id="height" min="6" max="16" value="${r.height}"><div id="issue" role="status">${issue()}</div>`;
}
function issue() {
  let r = current(),
    e = error(r);
  return e
    ? `<div class="warning">${icon("warn")}${e} ${r.hold ? btn("hold", "已核對") : r.name.length && r.name.length <= 13 ? btn("shrink", "縮小字高") : ""}</div>`
    : "";
}
function pin() {
  return `<label>指定針位<select id="pin">${Array.from({ length: 15 }, (_, i) => `<option ${i + 1 === s.pins[part] ? "selected" : ""} value="${i + 1}">第 ${i + 1} 針</option>`).join("")}</select></label>${conflict() ? '<div class="warning">針位重複，請改選其他針位。</div>' : ""}`;
}
function line() {
  return `<div class="inline">起訖方向<b>${s.reverse ? "右至左" : "左至右"}</b></div>${btn("flip", "交換起訖", "reset", "border")}<label>剪線連跳<select id="trim">${Array.from({ length: 9 }, (_, i) => `<option value="${i + 1}" ${s.trim === i + 1 ? "selected" : ""}>${i + 1} 次</option>`).join("")}</select></label><p>虛線標示路徑方向。機台 Jump Convert 設定待試繡核對。</p>`;
}
function body() {
  switch (tool) {
    case "text":
      if (mode === "C")
        return (
          textForm() +
          "<details><summary>文字線色</summary>" +
          swatches() +
          "</details>"
        );
      return (
        textForm() +
        "<hr><h3>文字線色</h3>" +
        swatches() +
        "<details><summary>更多配線設定</summary>" +
        pin() +
        "</details>"
      );
    case "layers":
      return list() + "<p>點選物件調整線色或文字。</p>";
    case "thread":
      return (
        '<label>色段<select id="part">' +
        labels
          .map(
            (l, i) =>
              `<option value="${i}" ${i === part ? "selected" : ""}>${num(i + 1)}　${l}</option>`,
          )
          .join("") +
        "</select></label>" +
        swatches() +
        pin()
      );
    case "line":
      return line();
    case "play":
      return player() + list();
    case "batch":
      return (
        queue() +
        '<label class="flag"><input type="checkbox" id="strict" ' +
        (s.strict ? "checked" : "") +
        "> 有異常就整批暫停</label>"
      );
    case "review":
      return review();
  }
}
function panel() {
  return `<aside><div class="inline"><h2>${tools[tool][1]}</h2>${ib("focus", "x", "收合屬性")}</div>${body()}<div class="more">${btn("related", "查看相關功能", "list")}</div></aside>`;
}
function nav(keys, cl = "") {
  return `<nav class="${cl}">${keys
    .split(" ")
    .map((t) =>
      btn(
        "tool:" + t,
        tools[t][1],
        tools[t][0],
        t === tool && !hidden ? "active" : "",
      ),
    )
    .join("")}</nav>`;
}
function studio() {
  return (
    nav("layers text thread line play batch", "rail") +
    board() +
    (hidden ? "" : panel())
  );
}
const steps = ["text", "thread", "line", "play", "review"],
  stepnames = ["設定繡字", "分配繡線", "安排走線", "預覽針序", "檢查與輸出"];
function guided() {
  let i = steps.indexOf(tool);
  return `<div class="steps">${steps.map((t, j) => btn("tool:" + t, `<span>${j + 1}</span>${stepnames[j]}`, "", j === i ? "active" : "")).join("")}</div><div class="guide"><aside><small>步驟　${num(i + 1)} / 05</small><h1>${stepnames[i]}</h1>${body()}<div class="guidefoot">${i ? btn("tool:" + steps[i - 1], "上一步", "left") : ""}${i < 4 ? btn("tool:" + steps[i + 1], "下一步", "arrow", "primary") : btn("tool:text", "返回文字", "text")}</div></aside>${board()}</div>`;
}
function queue() {
  return `<div class="inline"><h2>工單名單</h2>${btn("filter", filter ? "顯示全部" : "只看異常 " + s.rows.filter(error).length, "", filter ? "active" : "border")}</div><div class="rows">${s.rows.map((r, i) => (filter && !error(r) ? "" : `<div data-job="${i}" class="job ${i === row ? "active" : ""}"><input type="checkbox" data-idx="${i}" aria-label="勾選第 ${i + 2} 列" ${r.on ? "checked" : ""}><button data-act="row:${i}"><small>${r.code}</small><b>${esc(r.name) || "未填"}</b><span class="${error(r) ? "bad" : ""}">${error(r) || "已試排"}</span></button></div>`)).join("") || "<p>沒有異常列</p>"}</div><div class="inline"><b>勾選 ${s.rows.filter((r) => r.on).length} / 8</b>${btn("valid", "只選合格列", "check")}</div>`;
}
function batch() {
  return `<section class="batch"><small>山海紀念章　/　示範名單</small>${queue()}<label class="flag"><input type="checkbox" id="strict" ${s.strict ? "checked" : ""}> 有異常就整批暫停</label></section><section class="proof">${board()}<aside><div class="inline"><h2>個別調整</h2>${nav("text thread line play", "tabs")}</div>${body()}</aside></section>`;
}
function craft() {
  return `${hidden ? "" : `<aside><small>配線表　/　04 色段</small><h1>換色順序</h1>${list()}<hr>${nav("thread text line play", "tabs")}${tool === "thread" ? `<h3>${labels[part]}　·　${spools[colors.indexOf(s.colors[part])]}</h3>${swatches()}${pin()}` : body()}</aside>`}<section class="technical">${board()}<div class="strip">${s.colors.map((c, i) => `<button data-act="pick:${i}" class="${i === part ? "chosen" : ""}"><span class="thread" style="--c:${c}"></span>${num(i + 1)}　${labels[i]}</button>`).join("")}</div></section>`;
}
function player() {
  return `<div class="controls">${ib("prev", "prev", "前一針")}${ib("toggle", timer ? "pause" : "play", timer ? "暫停" : "播放", "primary")}${ib("next", "next", "後一針")}<output id="count">${progress} / 4000</output></div><input type="range" id="time" min="0" max="4000" value="${progress}" aria-label="針序進度">`;
}
function movie() {
  return `<div class="movie">${board()}${hidden ? "" : `<aside>${nav("play thread text line", "tabs")}${tool === "play" ? "<h2>換色定位</h2>" + list() + "<p>點色段跳至起針處，拖曳下方時間軸查看進度。</p>" : body()}</aside>`}</div><section class="deck"><div class="inline"><h3>針序時間軸</h3><small>示意動畫　·　4,000 針</small></div><div class="tracks"><i id="head"></i>${s.colors.map((c, i) => `<button style="--c:${c}" data-act="jump:${i}">${num(i + 1)}　${labels[i]}</button>`).join("")}</div>${player()}</section>`;
}
function review() {
  const batch = mode === "C" || tool === "batch",
    rows = batch ? s.rows.filter((r) => r.on) : [current()],
    bad = rows.filter(error),
    ok = rows.length - bad.length;
  let blocked = conflict() || !ok || ((!batch || s.strict) && bad.length);
  return `<h3>${batch ? "批次" : "單件"}試排 · TEMX-C1501</h3><div class="checkrow">已選 ${rows.length} 件　合格 ${ok} 件　異常 ${bad.length} 件</div>
 ${conflict() ? '<div class="warning">針位重複，請回配線調整。</div>' : ""}
 ${bad.map((r) => btn("row:" + s.rows.indexOf(r), r.code + "　" + error(r), "warn", "bad")).join("")}
 <p>剪線連跳 ${s.trim} 次　·　實機設定待驗</p>
 ${blocked ? '<b class="bad">暫停交件，請先修正或重選。</b>' : `<label class="flag"><input type="checkbox" id="verify" ${verified ? "checked" : ""}> 已核對原點與可繡範圍</label><button class="primary wide" id="finish" data-act="finish" ${verified ? "" : "disabled"}>模擬交件 ${ok} 件</button>`}
 <p>僅示範字寬、選列和針位檢查。沒有產生 DST，也不會寫入 USB。</p>`;
}
function gallery() {
  return `<div class="overview"><div class="inline"><div class="brand">${icon("logo")} Stitch Design</div>${btn("map", `系統架構 · ${features.length} 項`, "list", "border")}</div><small>工作區設計提案　 /　 01 — 05</small><h1>同一件繡樣，五種工作方式</h1><p>點選預覽即可操作。從左上角切換版本，保留本次修改。重新整理後復原範例。</p><div class="tiles">${Object.entries(
    versions,
  )
    .map(
      ([k, v]) =>
        `<button data-act="version:${k}" class="tile"><img src="${window.embedded?.[k] || k + ".png"}" alt="${v[0]}操作畫面"><span><b>${k}　${v[0]}</b>${icon("arrow")}</span><strong>${v[1]}</strong><p>${v[2]}</p></button>`,
    )
    .join(
      "",
    )}<section class="guidecard"><h2>功能索引</h2><p>查詢目前入口、操作條件與例外處理。</p><div class="categories">${[...new Set(groups.map((g) => g[1]))].map((c) => btn("area:" + c, c, "right")).join("")}</div></section></div><p>互動原型　·　所有繡樣、工單與針序皆為示意。請勿輸入真實名單。</p></div>`;
}
function change(k) {
  stop();
  mode = Object.hasOwn(versions, k) ? k : "home";
  hidden = false;
  grid = mode === "D";
  zoom = 100;
  filter = false;
  part = k === "D" ? 1 : 3;
  tool = { A: "text", B: "text", C: "text", D: "thread", E: "play" }[k];
  progress = k === "E" ? 3615 : 4000;
  verified = false;
  history.replaceState(null, "", "#" + mode);
  draw();
  window.scrollTo(0, 0);
}
function draw() {
  let prev = document.activeElement?.dataset.act;
  document.body.className = mode;
  $("#root").innerHTML =
    mode === "home"
      ? gallery()
      : bar() +
        "<main>" +
        { A: studio, B: guided, C: batch, D: craft, E: movie }[mode]() +
        "</main><footer><span>互動原型　·　不寫入機台</span>" +
        btn("reset", "重設範例", "reset") +
        "</footer>";
  tick();
  if (prev)
    document
      .querySelector('button[data-act="' + prev + '"]')
      ?.focus({ preventScroll: true });
}
function tick() {
  document.querySelectorAll(".clip").forEach((c, i) => {
    const phase = (progress - 1000 * i) / 1000;
    const shape = c.closest("svg").querySelectorAll(".stitched")[i];
    const r = shape.getBBox();
    c.setAttribute(
      "width",
      phase <= 0 ? 0 : phase >= 1 ? 600 : r.x - 2 + (r.width + 4) * phase,
    );
  });
  if ($("#head")) $("#head").style.left = progress / 40 + "%";
  if ($("#count")) $("#count").value = progress + " / 4000";
  if ($("#time")) $("#time").value = progress;
  if (tool === "play")
    document
      .querySelectorAll(".obj")
      .forEach((o, i) =>
        o.classList.toggle(
          "active",
          i === Math.min(3, Math.floor(progress / 1000)),
        ),
      );
}
function stop() {
  clearInterval(timer);
  timer = null;
}
function snapshot() {
  verified = false;
  undo.push(structuredClone(s));
  if (undo.length > 40) undo.shift();
}
function show(title, content, cl = "") {
  let d = $("dialog");
  d.className = cl;
  d.innerHTML =
    '<div class="inline"><h2>' +
    title +
    "</h2>" +
    ib("close", "x", "關閉") +
    "</div>" +
    content;
  if (!d.open) d.showModal();
}
function map() {
  stop();
  show(
    "功能架構與操作邏輯",
    `<div class="filters"><input aria-label="搜尋功能" id="query" placeholder="搜尋編號、功能、位置、限制" value="${esc(query)}"><select aria-label="流程" id="cat"><option value="">全部流程</option>${[...new Set(groups.map((g) => g[1]))].map((c) => `<option ${cat === c ? "selected" : ""}>${c}</option>`).join("")}</select><select aria-label="狀態" id="level"><option value="">全部狀態</option>${["可用", "限用", "待驗", "未提供"].map((c) => `<option ${level === c ? "selected" : ""}>${c}</option>`).join("")}</select></div><div id="totals"></div><details class="workflow"><summary>從原稿到試繡的運作流程</summary><p>專案與素材 → 圖層與針點 → 配線 → 走線 → 逐針檢視 → 單件或批次預檢 → 核對原點 → 寫入並回讀 → 現場試繡</p><p>批次先逐列套版，異常回原列修正。切換或修改後請重新核對。只有已完成的檔案列入續作進度。</p></details><div id="results"></div>`,
    "big",
  );
  results();
  $("#query").focus();
}
function results() {
  let total = 0,
    groupCount = 0;
  $("#results").innerHTML =
    groups
      .map(([id, area, title, _, kind, modules, input, action, fail]) => {
        if (cat && area !== cat) return "";
        const terms = query.toLowerCase().trim().split(/\s+/);
        let hits = features.filter(
          (f) =>
            f[0] === id &&
            (!level || f[5] === level) &&
            terms.every((term) => [area, title, ...f.slice(1)].join(" ").toLowerCase().includes(term)),
        );
        total += hits.length;
        if (!hits.length) return "";
        groupCount++;
        return `<details ${query || level || cat ? "open" : ""}><summary>${area}　/　${title}　·　${hits.length}</summary><div class="logic"><b>起點</b>${input}<b>處理</b>${action}<b>例外</b>${fail}<b>程式</b>${modules
          .split(" ")
          .map((x) => x + ".rs")
          .join(
            "、",
          )}</div>${hits.map(([g, id, t, route, detail, state]) => `<article><strong>${id}　${t}</strong><em>${state}</em><div>${route}</div><p>${detail}</p></article>`).join("")}</details>`;
      })
      .join("") || "<p>找不到相符的功能，請換個關鍵字。</p>";
  $("#totals").innerHTML =
    groupCount +
    " 組　·　" +
    total +
    ` / ${features.length} 項　` +
    btn("clear", "清除篩選") +
    btn("expand", "全部展開") +
    btn("collapse", "全部收合");
}
function setTool(t) {
  stop();
  tool = t;
  hidden = false;
  verified = false;
  if (t === "text") part = 3;
  if (t !== "play") progress = 4000;
}
document.addEventListener("click", (e) => {
  const b = e.target.closest("[data-act]");
  if (!b) return;
  let [a, v] = b.dataset.act.split(":"),
    n = Number(v),
    d = $("dialog");
  if (["clear", "expand", "collapse"].includes(a)) {
    if (a === "clear") {
      query = cat = level = "";
      map();
    } else
      document
        .querySelectorAll("#results details")
        .forEach((el) => (el.open = a === "expand"));
    return;
  }
  if (d.open) d.close();
  if (a === "gallery" || a === "version") return change(v);
  if (a === "switch") {
    stop();
    draw();
    return show(
      "切換工作區",
      Object.entries(versions)
        .map(([k, x]) =>
          btn(
            "version:" + k,
            k + "　" + x[0],
            "",
            k === mode ? "wide active" : "wide",
          ),
        )
        .join("") + btn("gallery", "五版總覽", "menu", "wide"),
    );
  }
  if (a === "close") return;
  if (a === "area") {
    cat = v;
    level = query = "";
    return map();
  }
  if (a === "map" || a === "related") {
    query = level = "";
    cat =
      a === "map"
        ? ""
        : {
            text: "畫布",
            thread: "配線",
            line: "走線",
            play: "逐針",
            batch: "批次",
            layers: "畫布",
          }[tool];
    if (timer) {
      stop();
      draw();
    }
    return map();
  }
  if (a === "review") {
    verified = false;
    stop();
    draw();
    return show("檢查與輸出", review());
  }
  if (a === "finish") {
    verified = false;
    draw();
    return show(
      "模擬完成",
      "<p>此流程到此結束。未建立檔案，未連線至機台。</p>" +
        btn("close", "回到工作區", "left", "border"),
    );
  }
  if (a === "reset") {
    s = init();
    undo = [];
    row = 0;
    return change(mode);
  }
  if (a === "undo" && undo.length) {
    s = undo.pop();
    verified = false;
  }
  if (a === "tool") setTool(v);
  if (a === "grid") grid = !grid;
  if (a === "focus") {
    hidden = !hidden;
    stop();
  }
  if (a === "plus") zoom = Math.min(180, zoom + 10);
  if (a === "minus") zoom = Math.max(60, zoom - 10);
  if (a === "fit") zoom = 100;
  if (a === "row") {
    row = n;
    setTool("text");
  }
  if (a === "filter") filter = !filter;
  if (a === "valid") {
    snapshot();
    s.rows.forEach((r) => (r.on = !error(r)));
  }
  if (a === "pick" || a === "jump") {
    if (a === "jump" || tool === "play") {
      setTool("play");
      progress = 1000 * n;
    } else setTool(n === 3 && mode !== "D" ? "text" : "thread");
    part = n;
  }
  if (a === "flip") {
    snapshot();
    s.reverse = !s.reverse;
  }
  if (a === "paint") {
    snapshot();
    s.colors[part] = colors[n];
  }
  if (a === "hold") {
    snapshot();
    current().hold = false;
  }
  if (a === "shrink") {
    snapshot();
    current().height = Math.max(
      6,
      Math.floor(80 / Array.from(current().name).length),
    );
  }
  if (a === "toggle") {
    if (timer) stop();
    else {
      if (progress >= 4000) progress = 0;
      timer = setInterval(() => {
        progress = Math.min(4000, progress + 8);
        tick();
        if (progress === 4000) {
          stop();
          draw();
        }
      }, 24);
    }
  }
  if (a === "prev" || a === "next") {
    stop();
    progress = Math.min(4000, Math.max(0, progress + (a === "prev" ? -1 : 1)));
  }
  draw();
});
document.addEventListener("input", (e) => {
  let el = e.target,
    k = el.id;
  if (k === "query") {
    query = el.value;
    results();
  }
  if (k === "verify") {
    verified = el.checked;
    $("#finish").disabled = !verified;
  }
  if (k === "time") {
    stop();
    progress = +el.value;
    tick();
    let p = $("[data-act=toggle]");
    p.innerHTML = icon("play");
    p.title = "播放";
    p.setAttribute("aria-label", "播放");
  }
  if (k === "name" || k === "height") {
    if (!el.dataset.saved) {
      snapshot();
      el.dataset.saved = "1";
      $("#undoSlot").innerHTML = ib("undo", "undo", "復原上次修改");
    }
    current()[k] = k === "height" ? +el.value : el.value;
    if (mode === "C") {
      const rows = $(".rows"),
        y = rows.scrollTop,
        head = rows.previousElementSibling;
      const wrap = document.createElement("div");
      wrap.innerHTML = queue();
      head.replaceWith(wrap.firstElementChild);
      rows.replaceWith(wrap.firstElementChild);
      $(".rows").scrollTop = y;
    }
    $("#mm").textContent = current().height + " mm";
    $("#issue").innerHTML = issue();
    $(".cloth").innerHTML = cloth();
    tick();
  }
});
document.addEventListener("change", (e) => {
  let el = e.target,
    k = el.id;
  if (k === "cat" || k === "level") {
    if (k === "cat") cat = el.value;
    else level = el.value;
    results();
    return;
  }
  if (k === "verify" || k === "query" || k === "time") return;
  if (k === "part") part = +el.value;
  if (["pin", "trim", "strict"].includes(k) || el.dataset.idx) {
    snapshot();
    if (k === "pin") s.pins[part] = +el.value;
    else if (k === "trim") s.trim = +el.value;
    else if (k === "strict") s.strict = el.checked;
    else s.rows[el.dataset.idx].on = el.checked;
  }
  if (k === "name" || k === "height") {
    delete el.dataset.saved;
    return;
  }
  draw();
});
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    query = cat = level = "";
    map();
  }
  if (e.target.matches("input,select") || $("dialog").open) return;
  if (mode === "E" && e.code === "Space" && e.target === document.body) {
    e.preventDefault();
    $("[data-act=toggle]").click();
  }
});
change(location.hash.slice(1));

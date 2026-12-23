# 分組卡片介面改版 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** 把 0.11 的介面換成分組卡片樣式，功能、入口、名稱、快捷鍵與 DST 位元組完全不變。

**Architecture:** 新增 `src/look.rs`，集中色票與共用元件；各面板只把既有控制項換成這些元件，事件處理程式碼原樣保留。固定主按鈕由 `look::body` 預留底部空間，面板內以 `look::dock` 把內容畫進去。

**Tech Stack:** Rust 2024、egui/eframe 0.33、專案內 `.local` 工具鏈。

**Spec:** `docs/superpowers/specs/2026-12-23-grouped-cards-design.md`

## Global Constraints

- 只改介面檔：`main.rs shell.rs studio.rs desk.rs workshop.rs sizing.rs panel.rs assist.rs navigator.rs picker.rs look.rs` 與 `scripts/navigation.rs`。核心模組與 `Cargo.*` 不得有差異。
- 既有按鈕與欄位名稱、提示文字、狀態訊息一字不改。
- 色碼、圓角、列高只能出現在 `look.rs`；針跡、繡框等畫布用色除外。
- 文字對比至少 4.5:1；列高 34，內文 15，說明 14。
- 提交時只加入自己改的檔案，不碰未提交的 0.11 檔案；不推送、不合併。

## Review Focus

- 視窗縮到 1000 × 650：主按鈕與它的確認勾選仍完整可見、可點。
- 游標停在畫布角落連續滾輪縮放到上下限：游標下的點不移動，到極限時畫面不漂移。
- 在數值欄輸入途中按 ⌘Z／復原：復原步數與 0.11 相同。
- 名單上千列、色段上百段：清單、播放軌道不會撐破版面或變慢。
- 名稱、字型檔名、錯誤訊息很長：截斷並可滑過看全文，不推擠右側欄位。

---

### Task 1: 共用樣式與元件

**Files:** Create `src/look.rs`；Modify `src/main.rs`（移出 `title primary val pair`，啟動改呼叫 `setup`）、`src/shell.rs`（`theme` 改用色票）

**Interfaces — Produces:**
`Look`（`panel card stage line field ink sub key soft on_key ok warn err off`）、`look(ui) -> &'static Look`、`setup(&Context)`、`visuals(dark) -> Visuals`、
`group(ui, head, body)`、`group_with(ui, head, tail, body)`、`row(ui, label, body)`、`num(ui, label, v, lo, hi, speed, unit) -> bool`、`xy(ui, label, x, y)`、
`switch(ui, &mut bool, label) -> Response`、`check(ui, &mut bool, label) -> Response`、`segs(ui, on: Option<usize>, labels) -> Option<usize>`、`pick(ui, &mut T, &[(T, &str)]) -> bool`、
`fold(ui, id, title, tail, open, body)`、`pad(ui, body)`、`note(ui, text)`、`alert(ui, text)`、`good(ui, text)`、`primary(ui, text) -> bool`、
`body(ui, salt, add)`、`dock(ui, add)`

- [x] 測試：`look::tests::contrast_is_readable`（兩套色票的 ink/sub/key/warn/err/on_key 對其底色 ≥ 4.5）、`controls_report_changes`（點 switch、check、segs 後值改變且標籤文字可被找到）、`dock_stays_visible`（內容 2000 px 高時主按鈕仍在 300 px 視窗內）
- [x] 實作後 `cargo test --bin stitch-design look` 通過，提交

### Task 2: 頂列、側欄、狀態列、畫布

**Files:** Modify `src/shell.rs`、`src/main.rs`、`src/navigator.rs`、`src/studio.rs:4`（`workspace`、`timeline`）；`scripts/navigation.rs`

**Interfaces — Produces:** `Status { text, tone }`（`From<&str>`、`From<String>`、`Deref<Target = str>`）、`done(text)`、`hint(text)`、`fail(text)`、`Studio::status_bar(&Context)`、`zoom_at(pan, zoom, by, d) -> (Vec2, f32)`

- [x] 測試：`zoom_keeps_the_point_under_the_cursor`（`d=(120,-80)`、連乘 60 次到上限再縮到下限，`(d-pan)/zoom` 漂移 < 0.01）、`status_keeps_message_and_tone`
- [x] 導覽測試改用 `look::setup` 與 `status_bar`；找不到標籤時先捲動右側或左側面板再點，不刪任何既有斷言
- [x] 全部測試與導覽測試通過，提交

### Task 3: 九個面板

**Files:** Modify `src/main.rs`（文字、物件、輸出）、`src/sizing.rs`、`src/workshop.rs`、`src/desk.rs`（配線、走線、機器、明細）、`src/studio.rs`（逐針、批次、節點）、`src/panel.rs`

- [x] 每頁依設計表把主按鈕與其確認勾選放進 `dock`；其餘設定依組別進卡片
- [x] 每完成兩至三頁：編譯、導覽測試、兩種尺寸截圖，修正後提交

### Task 4: 對話框

**Files:** Modify `src/assist.rs`、`src/picker.rs`、`src/navigator.rs`、`src/studio.rs`（描圖、工作表、批次進度）、`src/main.rs`（關閉、字型檢查、試排預覽）

- [x] 同一套元件；導覽測試、截圖、提交

### Task 5: 效能

**Files:** Modify `src/main.rs`、`src/studio.rs`、`src/desk.rs`

- [x] 先量：約 6 萬針的合成作品，改版前後每次 `ctx.run` 的時間
- [x] 針序快取：`Studio::flow(&mut self) -> Rc<Result<Vec<Point>>>`，圖層、機器設定、剪線門檻或輸出狀態不同才重算。測試 `flow_follows_every_edit`：改針點、改順序、改線色、改機器設定後，結果都等於直接計算
- [x] 復原快照：未變動時重用上一份快照。測試 `undo_steps_are_unchanged`：一串編輯後 `history` 與逐次 clone 的做法完全相同。做不到就保留原樣。結果：一份快照只要 0.012 ms，保留原樣；同一串輸入在 0.11 與新版重播，復原步驟逐步相同
- [x] 提交

### Task 6: 驗收

- [x] `cargo fmt --check`、全部測試、導覽測試、`cargo clippy` 不比基準多警告
- [x] 範例輸出雜湊與改版前逐檔相同；核心模組 `git diff` 為空
- [x] 九個畫面與主要對話框 × 兩種尺寸截圖，逐張檢查，做新舊對照圖
- [x] 逐項核對：0.11 介面中的文字標籤都還在新程式裡

# Stitch Design

用繁體中文設計文字與圖案、檢視針跡，為 Tajima TEMX-C1501 匯出 DST。macOS 與 Windows 共用 Rust 核心，離線使用，無帳號、訂閱或 USB 授權鎖。

**0.1.0 試繡版**　新輸出尚未完成實機驗收。請保留原檔與既有生產流程。預設 100 × 60 mm 為示範區域，四連零跳為待驗剪線設定。使用前依實際繡框、原點、針位與面板設定核對，先走框並試繡。

![繁中工作區](docs/workspace.png)

## 第一件作品

1. 在左側輸入文字，選擇字型與針法，按「加入文字物件」。初始畫面為範例，加入後才會列入輸出。也能匯入 SVG、PNG、JPEG 或 DST。多個物件預設置中，請調整位置避免疊繡。
2. 在物件區以 0.1 mm 為單位調整 X、Y 和針序。中央畫布可拖曳、縮放、播放及顯示移框。預覽色用於分辨色段，請自行核對機台實際用線。
3. 在右側設定**以原點為中心的矩形可繡區**，核對實際繡框後才開放輸出。輸入 1 至 8 碼大寫英數代碼，選擇資料夾或已掛載的 USB。程式寫入後回讀，遇同名異檔會停止該筆。
4. 按「另存專案」保留物件及針跡。專案會包含個資，請存於私人目錄。每次另存使用新檔名。「存為範本」只保存排版與機台參數，移除全部物件和名單。

## 針跡字庫

選擇「外加字型」可載入 TTF、OTF、TTC 第一個字型、針跡型 BX 或自建 `.stitchfont`。BX 由 ZigZag 解析，尚待實際字型驗收。字型請依作者授權使用。自建時，將每個物件在「自建針跡字庫」下對應到單一字元，再匯出全體字形。字庫保留字形針跡，不保留原檔檔頭。針跡字庫目前逐行加入，按字高縮放，須重新核對密度與基線。

## 批次

![虛構名單與異常提示](docs/batch.png)

先放置共用圖案，預留姓名位置。切到「批次名單」，用 UTF-8 CSV 或 XLSX 第一張表。第一列須有「姓名」，選填「學號」或「編號」與「代碼」。編號請用文字儲存，非文字欄位須先人工確認。每筆在共用圖案之後加入文字，請避免把範例姓名放在共用圖案裡。

```csv
姓名,學號,代碼
山河,0001,A0000001
山河,0002,A0000002
```

預檢會提示缺字、代碼重複及超框。可整批暫停或只送出通過項目。整批暫停針對送出前的資料錯誤，磁碟寫入中斷時不會回滾已完成項目。另存專案後可重開補出。已完成項目會跳過，請勿在同一工單中途更換版面。「檢視」可試排個別資料。檢查表含個資，請只儲存於本機私人目錄。試驗版將目的地限制為 255 個項目，建議使用空資料夾。

## 建置與測試

使用 Rust stable 1.95 或更新版本，macOS 需 Xcode Command Line Tools，Windows 需 MSVC 建置工具。初次建置須連網下載相依套件。

```sh
cargo test --locked
cargo run --release --locked --bin stitch-design
```

macOS 可再執行 `bash scripts/package-mac.sh`。Windows 執行檔位於 `target/release/stitch-design.exe`。測試包沒有正式簽章及公證。[雙平台建置](https://github.com/FW1201/stitch-design/actions) · [開發計畫與驗收矩陣](docs/PLAN.md)

## 來源與授權

Stitch Design 以 [GPL-3.0-only](LICENSE) 釋出。以獨立 egui 介面呼叫 [ZigZag v0.1.26](https://github.com/simpsoka/zigzag/tree/ef902527ed875e9eb801f1a0b25bf985220ac9ed) 的向量、描圖及針跡規劃核心，保留其 [Apache-2.0 授權](licenses/LICENSE)、[NOTICE](licenses/NOTICE) 及 [第三方聲明](licenses/THIRD-PARTY-NOTICES.md)。內建 [Noto Sans TC](https://github.com/notofonts/noto-cjk/tree/main/Sans/SubsetOTF/TC) 依 [OFL 1.1](licenses/OFL.txt) 散布。未包含 ProFont 程式、私有字庫、實際繡檔或名單。

## 驗收及重現

[試繡版驗證記錄](docs/VERIFICATION.md) 包含已驗項目、尚待實測的功能、可重現的 30 筆練習資料及兩平台打包步驟。

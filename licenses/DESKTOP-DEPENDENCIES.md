# Stitch Design v0.18.0 桌面版第三方依賴盤點

**這份清單僅核對套件與授權宣告，尚未經法務確認。** 發行前仍須核對適用條款、著作權聲明、授權全文、原始碼提供方式，以及安裝包實際內容。

本表保留各版本 Cargo 資訊中的授權原文與選項。上游 ZigZag 的 [授權](LICENSE)、[聲明](NOTICE)、[第三方聲明](THIRD-PARTY-NOTICES.md) 及 [字型授權](OFL.txt) 另附。

## 盤點範圍

依 Cargo.lock 和預設功能逐一查詢各目標。一般欄計入正常依賴鏈，巨集欄僅計入由程序巨集引入的套件。同一目標若有兩種途徑，歸入一般。排除主程式、測試與建置專用依賴。未逐一分析連結器保留的程式碼、作業系統框架、額外素材及安裝工具。

| 平台 | Rust 目標 | 一般 | 僅巨集 |
| --- | --- | ---: | ---: |
| Mac arm64 | `aarch64-apple-darwin` | 198 | 20 |
| Mac Intel | `x86_64-apple-darwin` | 199 | 20 |
| Win MSVC | `x86_64-pc-windows-msvc` | 212 | 21 |
| Win GNULLVM | `x86_64-pc-windows-gnullvm` | 212 | 21 |

在專案根目錄執行 `python3 scripts/desktop-licenses.py` 重建，加入 `--check` 可比對現有清單。需備妥 Cargo 快取。腳本使用 `cargo tree` 與 `cargo metadata`，兩者均指定 `--locked --offline`。

## 套件明細（共 261 組名稱與版本）

| 套件 | 版本 | 授權宣告 | Mac arm64 | Mac Intel | Win MSVC | Win GNULLVM | 來源 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `ab_glyph` | 0.2.33 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `ab_glyph_rasterizer` | 0.1.10 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `adler2` | 2.0.1 | `0BSD OR MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `ahash` | 0.8.17 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `anyhow` | 1.0.105 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `arboard` | 3.7.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `arrayref` | 0.3.9 | `BSD-2-Clause` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `arrayvec` | 0.7.9 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `atoi_simd` | 0.18.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `base64` | 0.23.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `bit-set` | 0.8.0 | `Apache-2.0 OR MIT` | — | — | 一般 | 一般 | crates.io |
| `bit-vec` | 0.8.0 | `Apache-2.0 OR MIT` | — | — | 一般 | 一般 | crates.io |
| `bitflags` | 1.3.2 | `MIT/Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `bitflags` | 2.13.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `block2` | 0.5.1 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `block2` | 0.6.2 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `bumpalo` | 3.20.4 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `bytemuck` | 1.25.2 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `bytemuck_derive` | 1.12.1 | `Zlib OR Apache-2.0 OR MIT` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `byteorder` | 1.5.1 | `Unlicense OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `byteorder-lite` | 0.1.0 | `Unlicense OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `bzip2` | 0.6.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `calamine` | 0.41.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `cfb` | 0.17.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `cfg-if` | 1.0.5 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `cgl` | 0.3.2 | `MIT / Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `clipboard-win` | 5.5.0 | `BSL-1.0` | — | — | 一般 | 一般 | crates.io |
| `codepage` | 0.1.3 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `codespan-reporting` | 0.12.0 | `Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `color_quant` | 1.1.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `constant_time_eq` | 0.6.2 | `CC0-1.0 OR MIT-0 OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `core-foundation` | 0.9.4 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `core-foundation-sys` | 0.8.7 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `core-graphics` | 0.23.2 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `core-graphics-types` | 0.1.3 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `core_detect` | 1.0.0 | `MIT/Apache-2.0` | — | 一般 | 一般 | 一般 | crates.io |
| `crc32fast` | 1.5.6 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `csv` | 1.4.0 | `Unlicense/MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `csv-core` | 0.1.13 | `Unlicense/MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `cursor-icon` | 1.2.0 | `MIT OR Apache-2.0 OR Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `data-url` | 0.3.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `debug_unsafe` | 0.1.4 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `dispatch` | 0.2.0 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `dispatch2` | 0.3.1 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | — | — | crates.io |
| `displaydoc` | 0.2.7 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `document-features` | 0.2.12 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `dpi` | 0.1.2 | `Apache-2.0 AND MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `ecolor` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `eframe` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `egui` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `egui-wgpu` | 0.33.3 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `egui-winit` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `egui_glow` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `emath` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `encoding_rs` | 0.8.44 | `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `epaint` | 0.33.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `epaint_default_fonts` | 0.33.3 | `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `equivalent` | 1.0.3 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `errno` | 0.3.15 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `error-code` | 3.4.0 | `BSL-1.0` | — | — | 一般 | 一般 | crates.io |
| `fast-float2` | 0.2.4 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `fastrand` | 2.5.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `fax` | 0.2.7 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `fdeflate` | 0.3.7 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `flate2` | 1.1.11 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `float-cmp` | 0.9.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `fnv` | 1.0.7 | `Apache-2.0 / MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `foldhash` | 0.2.0 | `Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `font-types` | 0.12.7 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `fontdb` | 0.24.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `foreign-types` | 0.5.0 | `MIT/Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `foreign-types-macros` | 0.2.4 | `MIT/Apache-2.0` | 巨集 | 巨集 | — | — | crates.io |
| `foreign-types-shared` | 0.3.1 | `MIT/Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `form_urlencoded` | 1.2.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `getrandom` | 0.4.4 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `gif` | 0.14.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `glow` | 0.16.0 | `MIT OR Apache-2.0 OR Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `glutin` | 0.32.3 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `glutin-winit` | 0.5.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `glutin_egl_sys` | 0.7.1 | `Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `glutin_wgl_sys` | 0.6.1 | `Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `gpu-allocator` | 0.27.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `half` | 2.7.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `harfrust` | 0.15.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `hashbrown` | 0.16.1 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `hashbrown` | 0.17.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `hexf-parse` | 0.2.1 | `CC0-1.0` | — | — | 一般 | 一般 | crates.io |
| `i_float` | 5.0.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `i_key_sort` | 0.12.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `i_overlay` | 9.3.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `i_shape` | 5.0.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `i_tree` | 0.20.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_collections` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_locale_core` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_normalizer` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_normalizer_data` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_properties` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_properties_data` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `icu_provider` | 2.4.0 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `idna` | 1.1.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `idna_adapter` | 1.2.2 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `image` | 0.25.10 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `image-webp` | 0.2.5 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `imagesize` | 0.15.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `indexmap` | 2.15.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `itoa` | 1.0.19 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `kurbo` | 0.11.3 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `kurbo` | 0.13.2 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `libbz2-rs-sys` | 0.2.8 | `bzip2-1.0.6` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `libc` | 0.2.192 | `MIT OR Apache-2.0` | 一般 | 一般 | — | — | crates.io |
| `libloading` | 0.8.9 | `ISC` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `libm` | 0.2.16 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `litemap` | 0.8.3 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `litrs` | 1.1.0 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `lock_api` | 0.4.14 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `log` | 0.4.35 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `memchr` | 2.8.4 | `Unlicense OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `memmap2` | 0.9.12 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `memoffset` | 0.9.1 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `miniz_oxide` | 0.8.9 | `MIT OR Zlib OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `miniz_oxide` | 0.9.1 | `MIT OR Zlib OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `moxcms` | 0.8.2 | `BSD-3-Clause OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `multiversion_no_op` | 1.0.0 | `Apache-2.0 OR MIT` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `naga` | 27.0.3 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `nix` | 0.32.0 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `nohash-hasher` | 0.2.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `num-traits` | 0.2.19 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `objc-sys` | 0.3.5 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2` | 0.5.3 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2` | 0.6.5 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-app-kit` | 0.2.2 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-app-kit` | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-core-foundation` | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-core-graphics` | 0.3.2 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-encode` | 4.1.0 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-foundation` | 0.2.2 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `objc2-foundation` | 0.3.2 | `MIT` | 一般 | 一般 | — | — | crates.io |
| `once_cell` | 1.21.4 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `ordered-float` | 5.5.1 | `MIT` | — | — | 一般 | 一般 | crates.io |
| `owned_ttf_parser` | 0.25.3 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `parking_lot` | 0.12.5 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `parking_lot_core` | 0.9.12 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `percent-encoding` | 2.3.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `pico-args` | 0.5.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `pin-project-lite` | 0.2.19 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `png` | 0.18.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `pollster` | 0.4.0 | `Apache-2.0/MIT` | — | — | 一般 | 一般 | crates.io |
| `polycool` | 0.4.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `potential_utf` | 0.1.6 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `presser` | 0.3.1 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `proc-macro2` | 1.0.107 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `profiling` | 1.0.18 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `pxfm` | 0.2.2 | `BSD-3-Clause OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `quick-error` | 2.0.1 | `MIT/Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `quick-xml` | 0.42.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `quote` | 1.0.47 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `range-alloc` | 0.1.5 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `raw-window-handle` | 0.6.2 | `MIT OR Apache-2.0 OR Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `read-fonts` | 0.46.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `renderdoc-sys` | 1.1.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `resvg` | 0.50.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `rfd` | 0.17.2 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `rgb` | 0.8.53 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `roxmltree` | 0.21.3 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `rustc-hash` | 1.1.0 | `Apache-2.0/MIT` | — | — | 一般 | 一般 | crates.io |
| `rustc-hash` | 2.1.5 | `Apache-2.0 OR MIT` | — | — | 一般 | 一般 | crates.io |
| `rustix` | 1.1.6 | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 一般 | 一般 | — | — | crates.io |
| `rustversion` | 1.0.23 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `ryu` | 1.0.23 | `Apache-2.0 OR BSL-1.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `scopeguard` | 1.2.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `serde` | 1.0.230 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `serde_core` | 1.0.230 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `serde_derive` | 1.0.230 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `serde_json` | 1.0.157 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `simd-adler32` | 0.3.10 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `simdutf8` | 0.1.5 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `simplecss` | 0.2.2 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `siphasher` | 1.0.5 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `skrifa` | 0.49.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `slotmap` | 1.1.1 | `Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `smallvec` | 1.16.7 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `smol_str` | 0.2.2 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `stable_deref_trait` | 1.2.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `static_assertions` | 1.1.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `strict-num` | 0.1.1 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `svgtypes` | 0.15.3 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `svgtypes` | 0.16.2 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `syn` | 2.0.119 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `syn` | 3.0.10 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `synstructure` | 0.14.0 | `MIT` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `tempfile` | 3.27.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `thiserror` | 1.0.69 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `thiserror` | 2.0.21 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `thiserror-impl` | 1.0.69 | `MIT OR Apache-2.0` | — | — | 巨集 | 巨集 | crates.io |
| `thiserror-impl` | 2.0.21 | `MIT OR Apache-2.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `tiff` | 0.11.3 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tiny-skia` | 0.12.0 | `BSD-3-Clause` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tiny-skia-path` | 0.12.0 | `BSD-3-Clause` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tinystr` | 0.8.5 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tinyvec` | 1.13.3 | `Zlib OR Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tracing` | 0.1.45 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `tracing-core` | 0.1.37 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `ttf-parser` | 0.25.1 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `type-map` | 0.5.1 | `MIT/Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `typed-path` | 0.13.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `unicode-bidi` | 0.3.18 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `unicode-ident` | 1.0.27 | `(MIT OR Apache-2.0) AND Unicode-3.0` | 巨集 | 巨集 | 一般 | 一般 | crates.io |
| `unicode-script` | 0.5.9 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `unicode-segmentation` | 1.14.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `unicode-vo` | 0.1.0 | `MIT/Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `unicode-width` | 0.2.3 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `url` | 2.5.9 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `usvg` | 0.50.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `utf8_iter` | 1.1.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `utf_types` | 1.0.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `uuid` | 1.30.0 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `vectorcraft-geom` | 0.25.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | Git ef902527ed875e9eb801f1a0b25bf985220ac9ed |
| `vectorcraft-trace` | 0.25.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | Git ef902527ed875e9eb801f1a0b25bf985220ac9ed |
| `web-time` | 1.1.0 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `webbrowser` | 1.2.8 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `weezl` | 0.1.12 | `MIT OR Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `wgpu` | 27.0.1 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `wgpu-core` | 27.0.3 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `wgpu-core-deps-windows-linux-android` | 27.0.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `wgpu-hal` | 27.0.4 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `wgpu-types` | 27.0.1 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows` | 0.58.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-core` | 0.58.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-implement` | 0.58.0 | `MIT OR Apache-2.0` | — | — | 巨集 | 巨集 | crates.io |
| `windows-interface` | 0.58.0 | `MIT OR Apache-2.0` | — | — | 巨集 | 巨集 | crates.io |
| `windows-link` | 0.101.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-link` | 0.2.1 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-result` | 0.2.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-strings` | 0.1.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-sys` | 0.101.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-sys` | 0.52.0 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-sys` | 0.61.2 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows-targets` | 0.52.6 | `MIT OR Apache-2.0` | — | — | 一般 | 一般 | crates.io |
| `windows_x86_64_gnullvm` | 0.52.6 | `MIT OR Apache-2.0` | — | — | — | 一般 | crates.io |
| `windows_x86_64_msvc` | 0.52.6 | `MIT OR Apache-2.0` | — | — | 一般 | — | crates.io |
| `winit` | 0.30.13 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `writeable` | 0.6.4 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `xmlwriter` | 0.1.0 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `yoke` | 0.8.4 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `yoke-derive` | 0.8.4 | `Unicode-3.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `zerocopy` | 0.8.66 | `BSD-2-Clause OR Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zerocopy-derive` | 0.8.66 | `BSD-2-Clause OR Apache-2.0 OR MIT` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `zerofrom` | 0.1.8 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zerofrom-derive` | 0.1.8 | `Unicode-3.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `zeroize` | 1.9.2 | `Apache-2.0 OR MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zeroize_derive` | 1.5.0 | `Apache-2.0 OR MIT` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `zerotrie` | 0.2.5 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zerovec` | 0.11.9 | `Unicode-3.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zerovec-derive` | 0.11.7 | `Unicode-3.0` | 巨集 | 巨集 | 巨集 | 巨集 | crates.io |
| `zigzag-core` | 0.1.26 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | Git ef902527ed875e9eb801f1a0b25bf985220ac9ed |
| `zip` | 9.10.1 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zlib-rs` | 0.6.10 | `Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zmij` | 1.0.23 | `MIT` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zopfli` | 0.8.4 | `Apache-2.0` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zune-core` | 0.5.5 | `MIT OR Apache-2.0 OR Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |
| `zune-jpeg` | 0.5.17 | `MIT OR Apache-2.0 OR Zlib` | 一般 | 一般 | 一般 | 一般 | crates.io |

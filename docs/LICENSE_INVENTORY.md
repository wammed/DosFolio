# DosFolio ライセンス一覧（確定版）

`scripts/generate-license-inventory.mjs` により `Cargo.lock` および `package-lock.json` から機械生成した一覧です。
非決定的な要素（生成日時・ローカルパス等）は含みません。再実行で同一内容が得られます。

```sh
node scripts/generate-license-inventory.mjs
```

## 特記事項（ランタイム同梱物・二重ライセンス選択）

- **Electron 同梱物**: Electron 本体は MIT だが、同梱される Chromium（BSD-3-Clause 他多数の第三者ライセンス）および FFmpeg（LGPL-2.1）を含む。バイナリ配布時は `LICENSE.electron.txt` と `LICENSES.chromium.html` を必ず同梱し、FFmpeg は差し替え可能な共有ライブラリ構成を崩さない。
- **DOMPurify**: `Apache-2.0 / MPL-2.0` の二重ライセンス。DosFolio では **Apache-2.0 を選択**する。
- **同梱データ — Public Suffix List** (`crates/dosfolio-core/assets/public_suffix_list.dat`): **MPL-2.0**（ファイル単位の弱コピーレフト）。出典: https://publicsuffix.org/list/public_suffix_list.dat / VERSION: `2026-12-23_14-22-00_UTC` / COMMIT: `fb7b2f6c14cfb03225337305b59adbc9a0fadc1e` / 取得日: `2027-01-01`（D28 サブドメイン一括許可の共有ドメイン判定に使用）。
- **今後の追加依存**: Tree-sitter 文法・TextMate 文法・テーマ・フォント等を追加した際は本スクリプトを再実行し、出典・ライセンスを記録する。

## Rust 依存（Cargo.lock: 170件）

| クレート | バージョン | ライセンス |
| --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| adler32furious | 0.1.2 | MIT OR Apache-2.0 |
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| ammonia | 4.2.8 | MIT OR Apache-2.0 |
| anstream | 1.0.1 | MIT OR Apache-2.0 |
| anstyle | 1.0.15 | MIT OR Apache-2.0 |
| anstyle-parse | 1.0.1 | MIT OR Apache-2.0 |
| anstyle-query | 1.1.6 | MIT OR Apache-2.0 |
| anstyle-wincon | 3.0.12 | MIT OR Apache-2.0 |
| base64 | 0.23.1 | MIT OR Apache-2.0 |
| bincode | 1.3.3 | MIT |
| bit-set | 0.8.0 | Apache-2.0 OR MIT |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT |
| bitflags | 2.13.3 | MIT OR Apache-2.0 |
| bon | 3.11.0 | MIT OR Apache-2.0 |
| bon-macros | 3.11.0 | MIT OR Apache-2.0 |
| caseless | 0.2.2 | MIT |
| cc | 1.16.0 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| chardetng | 0.1.17 | Apache-2.0 OR MIT |
| clap | 4.6.10 | MIT OR Apache-2.0 |
| clap_builder | 4.6.10 | MIT OR Apache-2.0 |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 |
| colorchoice | 1.0.6 | MIT OR Apache-2.0 |
| comrak | 1.4.0 | BSD-2-Clause |
| core_detect | 1.0.0 | MIT/Apache-2.0 |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| cssparser | 0.38.0 | MPL-2.0 |
| darling | 0.24.1 | MIT |
| darling_core | 0.24.1 | MIT |
| darling_macro | 0.24.1 | MIT |
| deranged | 0.5.9 | MIT OR Apache-2.0 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| dtoa | 1.0.11 | MIT OR Apache-2.0 |
| dtoa-short | 0.3.5 | MPL-2.0 |
| emojis | 0.9.1 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| entities | 1.0.1 | MIT |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| errno | 0.3.15 | MIT OR Apache-2.0 |
| fancy-regex | 0.16.2 | MIT |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| fearless_simd | 1.4.0 | Apache-2.0 OR MIT |
| fearless_simd_macros | 0.1.0 | Apache-2.0 OR MIT |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 |
| finl_unicode | 1.5.1 | (MIT OR Apache-2.0) AND Unicode-DFS-2016 |
| flate2 | 1.2.0 | MIT OR Apache-2.0 |
| fmt2io | 1.0.0 | MITNFA |
| fnv | 1.0.7 | Apache-2.0 / MIT |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| heck | 0.5.0 | MIT OR Apache-2.0 |
| html5ever | 0.40.1 | MIT OR Apache-2.0 |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| ident_case | 1.0.1 | MIT/Apache-2.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| is_terminal_polyfill | 1.70.2 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| libc | 0.2.192 | MIT OR Apache-2.0 |
| linked-hash-map | 0.5.6 | MIT/Apache-2.0 |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| litemap | 0.8.3 | Unicode-3.0 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| maplit | 1.0.2 | MIT/Apache-2.0 |
| markup5ever | 0.40.0 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| memchr-n | 0.1.10 | MIT OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| new_debug_unreachable | 1.0.6 | MIT |
| num-conv | 0.2.2 | MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| once_cell_polyfill | 1.70.2 | MIT OR Apache-2.0 |
| onig | 6.5.3 | MIT |
| onig_sys | 69.9.3 | MIT |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| phf | 0.13.1 | MIT |
| phf | 0.14.0 | MIT |
| phf_codegen | 0.14.0 | MIT |
| phf_generator | 0.14.0 | MIT |
| phf_shared | 0.13.1 | MIT |
| phf_shared | 0.14.0 | MIT |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| plist | 1.11.1 | MIT |
| potential_utf | 0.1.6 | Unicode-3.0 |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 |
| precomputed-hash | 0.1.1 | MIT |
| prettyplease | 0.3.2 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.113 | MIT OR Apache-2.0 |
| quick-xml | 0.43.0 | MIT |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| redox_syscall | 0.5.18 | MIT |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 |
| rustc-hash | 2.1.5 | Apache-2.0 OR MIT |
| rustix | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| same-file | 1.0.6 | Unlicense/MIT |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| shell-words | 1.1.1 | MIT/Apache-2.0 |
| shlex | 2.0.1 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| siphasher | 1.0.6 | MIT OR Apache-2.0 |
| sirocco | 0.4.3 | MIT OR Apache-2.0 |
| smallvec | 1.16.7 | MIT OR Apache-2.0 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| string_cache | 0.11.0 | MIT OR Apache-2.0 |
| string_cache_codegen | 0.11.2 | MIT OR Apache-2.0 |
| strsim | 0.11.1 | MIT |
| syn | 3.0.12 | MIT OR Apache-2.0 |
| synstructure | 0.14.0 | MIT |
| syntect | 5.3.0 | MIT |
| tendril | 0.5.1 | MIT OR Apache-2.0 |
| terminal_size | 0.4.4 | MIT OR Apache-2.0 |
| thiserror | 2.0.27 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.27 | MIT OR Apache-2.0 |
| time | 0.3.55 | MIT OR Apache-2.0 |
| time-core | 0.1.9 | MIT OR Apache-2.0 |
| time-macros | 0.2.32 | MIT OR Apache-2.0 |
| tinystr | 0.8.5 | Unicode-3.0 |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_edit | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| typed-arena | 2.0.2 | MIT |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-normalization | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| utf8parse | 0.2.2 | Apache-2.0 OR MIT |
| walkdir | 2.5.1 | Unlicense/MIT |
| web_atoms | 0.3.0 | MIT OR Apache-2.0 |
| winapi-util | 0.1.11 | Unlicense OR MIT |
| windows-link | 0.101.0 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| winnow | 1.0.5 | MIT |
| writeable | 0.6.4 | Unicode-3.0 |
| xdg | 3.0.0 | Apache-2.0 OR MIT |
| yaml-rust | 0.4.5 | MIT/Apache-2.0 |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zlib-rs | 0.6.10 | Zlib |
| zmij | 1.0.23 | MIT |

## npm 依存（package-lock.json: 164件）

| パッケージ | バージョン | ライセンス | 種別 |
| --- | --- | --- | --- |
| @codemirror/autocomplete | 6.20.4 | MIT | prod |
| @codemirror/commands | 6.11.2 | MIT | prod |
| @codemirror/language | 6.13.1 | MIT | prod |
| @codemirror/lint | 6.9.8 | MIT | prod |
| @codemirror/search | 6.7.3 | MIT | prod |
| @codemirror/state | 6.7.6 | MIT | prod |
| @codemirror/streamparser | 6.0.0 | MIT | prod |
| @codemirror/view | 6.44.5 | MIT | prod |
| @electron-internal/extract-zip | 1.0.11 | MIT | dev |
| @electron/get | 5.1.1 | MIT | dev |
| @jridgewell/gen-mapping | 0.3.13 | MIT | dev |
| @jridgewell/remapping | 2.3.5 | MIT | dev |
| @jridgewell/resolve-uri | 3.1.3 | MIT | dev |
| @jridgewell/sourcemap-codec | 1.6.0 | MIT | dev |
| @jridgewell/trace-mapping | 0.3.31 | MIT | dev |
| @lezer/common | 1.5.7 | MIT | prod |
| @lezer/highlight | 1.2.5 | MIT | prod |
| @lezer/lr | 1.4.14 | MIT | prod |
| @marijn/find-cluster-break | 1.0.4 | MIT | prod |
| @mermaid-js/core | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-agentflow | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-architecture | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-block | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-c4 | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-class | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-cynefin | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-er | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-eventmodeling | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-flowchart | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-gantt | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-gitgraph | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-info | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-ishikawa | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-journey | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-json | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-kanban | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-mindmap | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-packet | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-pie | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-quadrant | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-radar | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-railroad | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-requirement | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-sankey | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-sequence | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-state | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-timeline | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-treemap | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-treeview | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-usecase | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-venn | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-wardley | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-xychart | 13.0.0 | MIT | prod |
| @mermaid-js/diagram-zenuml | 13.0.0 | MIT | prod |
| @mermaid-js/mermaid-base | 13.0.0 | MIT | prod |
| @mermaid-js/shared | 13.0.0 | MIT | prod |
| @oxc-project/types | 0.164.0 | MIT | dev |
| @rolldown/binding-android-arm-eabi | 1.6.0 | MIT | dev |
| @rolldown/binding-android-arm64 | 1.6.0 | MIT | dev |
| @rolldown/binding-darwin-arm64 | 1.6.0 | MIT | dev |
| @rolldown/binding-darwin-x64 | 1.6.0 | MIT | dev |
| @rolldown/binding-freebsd-x64 | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-arm-gnueabihf | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-arm64-gnu | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-arm64-musl | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-ppc64-gnu | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-s390x-gnu | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-x64-gnu | 1.6.0 | MIT | dev |
| @rolldown/binding-linux-x64-musl | 1.6.0 | MIT | dev |
| @rolldown/binding-openharmony-arm64 | 1.6.0 | MIT | dev |
| @rolldown/binding-wasm32-wasi | 1.6.0 | MIT | dev |
| @rolldown/binding-win32-arm64-msvc | 1.6.0 | MIT | dev |
| @rolldown/binding-win32-x64-msvc | 1.6.0 | MIT | dev |
| @rolldown/pluginutils | 1.1.2 | MIT | dev |
| @sveltejs/acorn-typescript | 1.0.13 | MIT | dev |
| @sveltejs/load-config | 0.2.4 | MIT | dev |
| @sveltejs/ts-content-mapper | 0.2.2 | MIT | dev |
| @sveltejs/vite-plugin-svelte | 7.4.0 | MIT | dev |
| @types/estree | 1.0.11 | MIT | dev |
| @types/katex | 0.16.8 | MIT | dev |
| @types/node | 24.19.5 | MIT | dev |
| @typescript/typescript-aix-ppc64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-android-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-darwin-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-darwin-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-freebsd-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-freebsd-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-arm | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-loong64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-mips64el | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-ppc64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-riscv64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-s390x | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-linux-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-netbsd-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-netbsd-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-openbsd-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-openbsd-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-sunos-x64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-win32-arm64 | 7.1.2 | Apache-2.0 | dev |
| @typescript/typescript-win32-x64 | 7.1.2 | Apache-2.0 | dev |
| acorn | 8.19.2 | MIT | dev |
| chokidar | 4.0.3 | MIT | dev |
| codemirror | 6.0.2 | MIT | prod |
| commander | 15.1.0 | MIT | prod |
| crelt | 1.0.7 | MIT | prod |
| debug | 4.4.3 | MIT | dev |
| dedent-js | 1.0.1 | MIT | dev |
| detect-libc | 2.1.2 | Apache-2.0 | dev |
| devalue | 6.0.4 | MIT | dev |
| electron | 45.8.3 | MIT | dev |
| env-paths | 3.0.0 | MIT | dev |
| esm-env | 1.2.2 | MIT | dev |
| esrap | 2.4.2 | MIT | dev |
| fdir | 6.5.0 | MIT | dev |
| fsevents | 2.3.3 | MIT | dev |
| graceful-fs | 4.2.12 | BlueOak-1.0.0 | dev |
| is-reference | 3.0.3 | MIT | dev |
| katex | 0.19.6 | MIT | prod |
| lightningcss | 1.33.0 | MPL-2.0 | dev |
| lightningcss-android-arm64 | 1.33.0 | MPL-2.0 | dev |
| lightningcss-darwin-arm64 | 1.33.0 | MPL-2.0 | dev |
| lightningcss-darwin-x64 | 1.33.0 | MPL-2.0 | dev |
| lightningcss-freebsd-x64 | 1.33.0 | MPL-2.0 | dev |
| lightningcss-linux-arm-gnueabihf | 1.33.0 | MPL-2.0 | dev |
| lightningcss-linux-arm64-gnu | 1.33.0 | MPL-2.0 | dev |
| lightningcss-linux-arm64-musl | 1.33.0 | MPL-2.0 | dev |
| lightningcss-linux-x64-gnu | 1.33.0 | MPL-2.0 | dev |
| lightningcss-linux-x64-musl | 1.33.0 | MPL-2.0 | dev |
| lightningcss-win32-arm64-msvc | 1.33.0 | MPL-2.0 | dev |
| lightningcss-win32-x64-msvc | 1.33.0 | MPL-2.0 | dev |
| locate-character | 3.0.0 | MIT | dev |
| magic-string | 0.30.21 | MIT | dev |
| mermaid | 13.0.0 | MIT | prod |
| mri | 1.2.0 | MIT | dev |
| ms | 2.1.3 | MIT | dev |
| nanoid | 3.3.20 | MIT | dev |
| napi-windows-process-start-time | 0.1.0 | MIT | dev |
| obug | 3.0.0 | MIT | dev |
| picocolors | 1.1.1 | ISC | dev |
| picomatch | 4.0.7 | MIT | dev |
| postcss | 8.5.35 | MIT | dev |
| progress | 2.0.3 | MIT | dev |
| readdirp | 4.1.2 | MIT | dev |
| rolldown | 1.6.0 | MIT | dev |
| sade | 1.8.1 | MIT | dev |
| scule | 1.3.0 | MIT | dev |
| semver | 7.8.6 | ISC | dev |
| source-map-js | 1.3.0 | BSD-3-Clause | dev |
| style-mod | 4.1.5 | MIT | prod |
| sumchecker | 3.0.1 | Apache-2.0 | dev |
| svelte | 5.63.1 | MIT | dev |
| svelte-check | 4.8.2 | MIT | dev |
| svelte2tsx | 0.7.68 | MIT | dev |
| tinyglobby | 0.2.17 | MIT | dev |
| typescript | 7.1.2 | Apache-2.0 | dev |
| undici | 7.30.5 | MIT | dev |
| undici-types | 7.24.6 | MIT | dev |
| vite | 8.4.6 | MIT | dev |
| vitefu | 1.1.4 | MIT | dev |
| vscode-jsonrpc | 8.2.1 | MIT | dev |
| w3c-keyname | 2.2.8 | MIT | prod |
| zimmerframe | 1.1.5 | MIT | dev |

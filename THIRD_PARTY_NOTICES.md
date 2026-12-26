# k-viewer Third-Party Notices

이 문서는 `scripts/generate-notices.ps1`로 `Cargo.lock` 기반 `cargo metadata`에서 자동 생성됩니다.

- 프로젝트 버전: `0.1.5`
- 대상 플랫폼: `x86_64-pc-windows-msvc`
- 외부 크레이트 수: **344개**
- 카피레프트(GPL/LGPL/AGPL/SSPL) 감지: **0건**
- 자체 코드 라이선스: MIT License ([LICENSE](LICENSE))
- 번들 SQLite3: `rusqlite`(`bundled`)를 통해 포함된 SQLite C 소스는 Public Domain입니다.

## 주요 직접 의존성

| 크레이트 | 버전 | 라이선스 | 용도 |
|---|---|---|---|
| `gpui` | `0.3.0` | `Apache-2.0` | Windows D3D11/DirectWrite UI 프레임워크 (고정 버전 =0.3.0) |
| `gpui_platform` | `0.3.0` | `Apache-2.0` | GPUI 플랫폼 어댑터 (고정 버전 =0.3.0) |
| `encoding_rs` | `0.8.44` | `(Apache-2.0 OR MIT) AND BSD-3-Clause` | UTF-8/UTF-16/CP949(EUC_KR) 스트리밍 텍스트 디코딩 |
| `rusqlite` | `0.32.1` | `MIT` | SQLite3 Rust 바인딩 (bundled SQLite는 Public Domain) |
| `blake3` | `1.8.9` | `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | BookKey 파일 식별용 스트리밍 BLAKE3 해시 |
| `flate2` | `1.1.11` | `MIT OR Apache-2.0` | ZIP/EPUB Deflate 해제 (Pure Rust/zlib 호환) |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` | ZIP 항목 CRC32 무결성 검증 |
| `roxmltree` | `0.21.3` | `MIT OR Apache-2.0` | EPUB container.xml/OPF/NCX/XHTML XML 파서 |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | EPUB 삽화 디코딩 (png, jpeg, gif, webp) |
| `unicode-segmentation` | `1.14.0` | `MIT OR Apache-2.0` | 확장 자소 클러스터 경계 분할 |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | 설정/상태 JSON 직렬화 및 역직렬화 |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | settings.json / state.json 처리 |
| `thiserror` | `2.0.24` | `MIT OR Apache-2.0` | 구조화된 도메인 오류 타입 |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | EPUB 내부 경로 퍼센트 디코딩 |
| `sevenz-rust2` | `0.20.2` | `Apache-2.0` | 순수 Rust 7z 아카이브 내부 TXT 해제 (Apache-2.0) |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | Windows Single Instance Mutex/Named Pipe IPC 바인딩 |

## 라이선스 분포 요약

| 라이선스 표현식 | 크레이트 수 |
|---|---:|
| `MIT OR Apache-2.0` | 167 |
| `MIT` | 54 |
| `Apache-2.0 OR MIT` | 26 |
| `Unicode-3.0` | 22 |
| `Apache-2.0` | 14 |
| `MIT/Apache-2.0` | 14 |
| `Unlicense OR MIT` | 9 |
| `BSD-3-Clause` | 7 |
| `BSD-2-Clause` | 4 |
| `MIT OR Apache-2.0 OR Zlib` | 4 |
| `Zlib` | 3 |
| `Zlib OR Apache-2.0 OR MIT` | 3 |
| `Apache-2.0/MIT` | 2 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 |
| `BSD-3-Clause OR Apache-2.0` | 2 |
| `CC0-1.0 OR MIT-0 OR Apache-2.0` | 2 |
| `MIT OR Zlib OR Apache-2.0` | 2 |
| `(Apache-2.0 OR MIT) AND BSD-3-Clause` | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `CC0-1.0 OR Apache-2.0` | 1 |
| `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | 1 |
| `CC0-1.0 OR MIT-0` | 1 |

## 주요 퍼미시브 라이선스 고지

아래 외부 크레이트는 모두 MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, Zlib, Unicode-3.0, CC0-1.0, Unlicense, 0BSD, BSL-1.0 등 허용적(permissive) 라이선스로 배포됩니다. 각 이중/삼중 라이선스(`OR`) 크레이트는 사용 조건에 따라 MIT 또는 Apache-2.0 등 호환 조건을 선택하여 사용할 수 있습니다. 원본 저작권 고지 및 라이선스 전문은 각 크레이트 저장소 및 Cargo 패키지 원본에 포함됩니다.

- **MIT**: 저작권 표시 및 허가 고지를 모든 사본 또는 중요한 부분에 포함해야 합니다.
- **Apache-2.0**: 라이선스 사본, 저작권/특허 고지 및 수정 사항 안내를 유지해야 합니다.
- **BSD-2-Clause / BSD-3-Clause**: 재배포 시 저작권 표시 및 보증 부인 문구를 유지해야 합니다.
- **Unicode-3.0**: Unicode 데이터·소프트웨어 고지문을 유지해야 합니다.
- **Zlib**: 원본 출처 왜곡 금지 및 라이선스 고지를 유지해야 합니다.
- **SQLite (Public Domain)**: `rusqlite` bundled 빌드에 포함된 SQLite는 퍼블릭 도메인입니다.

## 전체 외부 크레이트 목록 (344개)

| Crate | Version | License | Repository |
|---|---|---|---|
| `accesskit` | `0.24.1` | `MIT OR Apache-2.0` | https://github.com/AccessKit/accesskit |
| `accesskit_consumer` | `0.38.0` | `MIT OR Apache-2.0` | https://github.com/AccessKit/accesskit |
| `accesskit_windows` | `0.34.0` | `MIT OR Apache-2.0` | https://github.com/AccessKit/accesskit |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` | https://github.com/oyvindln/adler2 |
| `ahash` | `0.8.17` | `MIT OR Apache-2.0` | https://github.com/tkaitchuck/ahash |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | https://github.com/BurntSushi/aho-corasick |
| `aligned` | `0.4.3` | `MIT OR Apache-2.0` | https://github.com/rust-embedded-community/aligned |
| `aligned-vec` | `0.6.4` | `MIT` | https://github.com/sarah-ek/aligned-vec/ |
| `allocator-api2` | `0.2.22` | `MIT OR Apache-2.0` | https://github.com/zakarumych/allocator-api2 |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | https://github.com/dtolnay/anyhow |
| `arg_enum_proc_macro` | `0.3.4` | `MIT` | https://github.com/lu-zero/arg_enum_proc_macro |
| `arrayref` | `0.3.9` | `BSD-2-Clause` | https://github.com/droundy/arrayref |
| `arrayvec` | `0.7.9` | `MIT OR Apache-2.0` | https://github.com/bluss/arrayvec |
| `as-slice` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/japaric/as-slice |
| `async-channel` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-channel |
| `async-task` | `4.8.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/async-task |
| `autocfg` | `1.5.2` | `Apache-2.0 OR MIT` | https://github.com/cuviper/autocfg |
| `av-scenechange` | `0.14.1` | `MIT` | https://github.com/rust-av/av-scenechange |
| `av1-grain` | `0.2.5` | `BSD-2-Clause` | https://github.com/rust-av/av1-grain |
| `avif-serialize` | `0.8.9` | `BSD-3-Clause` | https://github.com/kornelski/avif-serialize |
| `backtrace` | `0.3.77` | `MIT OR Apache-2.0` | https://github.com/rust-lang/backtrace-rs |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | https://github.com/marshallpierce/rust-base64 |
| `bit_field` | `0.10.4` | `MIT OR Apache-2.0` | https://github.com/phil-opp/rust-bit-field |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags |
| `bitstream-io` | `4.10.0` | `MIT/Apache-2.0` | https://github.com/tuffy/bitstream-io |
| `blake3` | `1.8.9` | `CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception` | https://github.com/BLAKE3-team/BLAKE3 |
| `built` | `0.8.1` | `MIT` | https://github.com/lukaslueg/built |
| `bumpalo` | `3.20.4` | `MIT OR Apache-2.0` | https://github.com/fitzgen/bumpalo |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/bytemuck |
| `bytemuck_derive` | `1.12.1` | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/bytemuck |
| `byteorder` | `1.5.1` | `Unlicense OR MIT` | https://github.com/BurntSushi/byteorder |
| `byteorder-lite` | `0.1.0` | `Unlicense OR MIT` | https://github.com/image-rs/byteorder-lite |
| `bytes` | `1.12.2` | `MIT` | https://github.com/tokio-rs/bytes |
| `cc` | `1.16.0` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if |
| `color_quant` | `1.1.0` | `MIT` | https://github.com/image-rs/color_quant.git |
| `concurrent-queue` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/concurrent-queue |
| `constant_time_eq` | `0.6.2` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://codeberg.org/cesarb/constant_time_eq |
| `convert_case` | `0.10.0` | `MIT` | https://github.com/rutrum/convert-case |
| `core_detect` | `1.0.0` | `MIT/Apache-2.0` | https://github.com/thomcc/core_detect |
| `core_maths` | `0.1.1` | `MIT` | https://github.com/robertbastian/core_maths |
| `cpufeatures` | `0.3.2` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` | https://github.com/srijs/rust-crc32fast |
| `crossbeam-deque` | `0.8.8` | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-epoch` | `0.9.21` | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `crossbeam-utils` | `0.8.23` | `MIT OR Apache-2.0` | https://github.com/crossbeam-rs/crossbeam |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `derive_more` | `2.1.1` | `MIT` | https://github.com/JelteF/derive_more |
| `derive_more-impl` | `2.1.1` | `MIT` | https://github.com/JelteF/derive_more |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | https://github.com/yaahc/displaydoc |
| `dunce` | `1.0.5` | `CC0-1.0 OR MIT-0 OR Apache-2.0` | https://gitlab.com/kornelski/dunce |
| `dyn-clone` | `1.0.20` | `MIT OR Apache-2.0` | https://github.com/dtolnay/dyn-clone |
| `either` | `1.19.0` | `MIT OR Apache-2.0` | https://github.com/rayon-rs/either |
| `embed-resource` | `3.0.12` | `MIT` | https://github.com/nabijaczleweli/rust-embed-resource |
| `encoding_rs` | `0.8.44` | `(Apache-2.0 OR MIT) AND BSD-3-Clause` | https://github.com/hsivonen/encoding_rs |
| `enumn` | `0.1.14` | `MIT OR Apache-2.0` | https://github.com/dtolnay/enumn |
| `equator` | `0.4.2` | `MIT` | https://github.com/sarah-ek/equator/ |
| `equator-macro` | `0.4.2` | `MIT` | https://github.com/sarah-ek/equator/ |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent |
| `etagere` | `0.2.15` | `MIT/Apache-2.0` | https://github.com/nical/etagere |
| `euclid` | `0.22.14` | `MIT OR Apache-2.0` | https://github.com/servo/euclid |
| `event-listener` | `5.4.2` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener |
| `event-listener-strategy` | `0.5.4` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/event-listener-strategy |
| `exr` | `1.74.3` | `BSD-3-Clause` | https://github.com/johannesvollmer/exrs |
| `fallible-iterator` | `0.3.0` | `MIT/Apache-2.0` | https://github.com/sfackler/rust-fallible-iterator |
| `fallible-streaming-iterator` | `0.1.9` | `MIT/Apache-2.0` | https://github.com/sfackler/fallible-streaming-iterator |
| `fax` | `0.2.7` | `MIT` | https://github.com/pdf-rs/fax |
| `fdeflate` | `0.3.7` | `MIT OR Apache-2.0` | https://github.com/image-rs/fdeflate |
| `find-msvc-tools` | `0.1.18` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cc-rs |
| `flate2` | `1.1.11` | `MIT OR Apache-2.0` | https://github.com/rust-lang/flate2-rs |
| `float-cmp` | `0.9.0` | `MIT` | https://github.com/mikedilger/float-cmp |
| `flume` | `0.12.0` | `Apache-2.0/MIT` | https://github.com/zesterer/flume |
| `foldhash` | `0.2.0` | `Zlib` | https://github.com/orlp/foldhash |
| `font-types` | `0.12.7` | `MIT OR Apache-2.0` | https://github.com/googlefonts/fontations |
| `fontdb` | `0.24.0` | `MIT` | https://github.com/RazrFalcon/fontdb |
| `form_urlencoded` | `1.2.3` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `futures` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-executor` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-io` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-macro` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-sink` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/futures-rs |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `getrandom` | `0.4.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `gif` | `0.14.2` | `MIT OR Apache-2.0` | https://github.com/image-rs/image-gif |
| `gpui` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_derive_refineable` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_http_client` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_platform` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_platform_windows` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_refineable` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_renderer_d3d11` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_scheduler` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_shared_string` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_sum_tree` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui_util` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `gpui-macros` | `0.3.0` | `Apache-2.0` | https://github.com/zed-industries/gpui |
| `half` | `2.7.1` | `MIT OR Apache-2.0` | https://github.com/VoidStarKat/half-rs |
| `harfrust` | `0.12.0` | `MIT` | https://github.com/harfbuzz/harfrust |
| `hash32` | `0.3.1` | `MIT OR Apache-2.0` | https://github.com/japaric/hash32 |
| `hashbrown` | `0.14.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.16.1` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.17.2` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashlink` | `0.9.1` | `MIT OR Apache-2.0` | https://github.com/kyren/hashlink |
| `heapless` | `0.9.4` | `MIT OR Apache-2.0` | https://github.com/rust-embedded/heapless |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | https://github.com/withoutboats/heck |
| `http` | `1.6.0` | `MIT OR Apache-2.0` | https://github.com/hyperium/http |
| `http-body` | `1.1.0` | `MIT` | https://github.com/hyperium/http-body |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_locale_fallback` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_locale_fallback_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_segmenter` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `icu_segmenter_data` | `2.4.0` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/idna_adapter |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | https://github.com/image-rs/image |
| `image-webp` | `0.2.5` | `MIT OR Apache-2.0` | https://github.com/image-rs/image-webp |
| `imagesize` | `0.15.0` | `MIT` | https://github.com/Roughsketch/imagesize |
| `imgref` | `1.12.3` | `CC0-1.0 OR Apache-2.0` | https://github.com/kornelski/imgref |
| `indexmap` | `2.15.0` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap |
| `inventory` | `0.3.29` | `MIT OR Apache-2.0` | https://github.com/dtolnay/inventory |
| `itertools` | `0.14.0` | `MIT OR Apache-2.0` | https://github.com/rust-itertools/itertools |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `jiff` | `0.2.46` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-core` | `0.1.8` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-static` | `0.2.46` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb` | `0.1.10` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jiff-tzdb-platform` | `0.1.3` | `Unlicense OR MIT` | https://github.com/BurntSushi/jiff |
| `jobserver` | `0.1.36` | `MIT OR Apache-2.0` | https://github.com/rust-lang/jobserver-rs |
| `kurbo` | `0.13.2` | `Apache-2.0 OR MIT` | https://github.com/linebender/kurbo |
| `lebe` | `0.5.3` | `BSD-3-Clause` | https://github.com/johannesvollmer/lebe |
| `libc` | `0.2.192` | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc |
| `libm` | `0.2.16` | `MIT` | https://github.com/rust-lang/compiler-builtins |
| `libsqlite3-sys` | `0.30.1` | `MIT` | https://github.com/rusqlite/rusqlite |
| `litemap` | `0.8.3` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | https://github.com/rust-lang/log |
| `loop9` | `0.1.5` | `MIT` | https://gitlab.com/kornelski/loop9.git |
| `lyon_geom` | `1.0.20` | `MIT OR Apache-2.0` | https://github.com/nical/lyon |
| `lyon_path` | `1.0.19` | `MIT OR Apache-2.0` | https://github.com/nical/lyon |
| `lzma-rust2` | `0.16.5` | `Apache-2.0` | https://github.com/hasenbanck/lzma-rust2/ |
| `maybe-rayon` | `0.1.1` | `MIT` | https://github.com/shssoichiro/maybe-rayon |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `memmap2` | `0.9.12` | `MIT OR Apache-2.0` | https://github.com/RazrFalcon/memmap2-rs |
| `miniz_oxide` | `0.8.9` | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `moxcms` | `0.8.2` | `BSD-3-Clause OR Apache-2.0` | https://github.com/awxkee/moxcms.git |
| `multiversion` | `0.8.1` | `MIT OR Apache-2.0` | https://github.com/calebzulawski/multiversion |
| `multiversion_no_op` | `1.0.0` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/multiversion_no_op |
| `multiversion-macros` | `0.8.1` | `MIT OR Apache-2.0` | https://github.com/calebzulawski/multiversion |
| `new_debug_unreachable` | `1.0.6` | `MIT` | https://github.com/mbrubeck/rust-debug-unreachable |
| `no_std_io2` | `0.9.4` | `Apache-2.0 OR MIT` | https://github.com/wcampbell0x2a/no-std-io2 |
| `nom` | `8.0.0` | `MIT` | https://github.com/rust-bakery/nom |
| `noop_proc_macro` | `0.3.0` | `MIT` | https://github.com/lu-zero/noop_proc_macro |
| `ntapi` | `0.4.3` | `Apache-2.0 OR MIT` | https://github.com/MSxDOS/ntapi |
| `num_cpus` | `1.17.0` | `MIT OR Apache-2.0` | https://github.com/seanmonstar/num_cpus |
| `num-bigint` | `0.4.8` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-bigint |
| `num-derive` | `0.4.2` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-derive |
| `num-integer` | `0.1.47` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-integer |
| `num-rational` | `0.4.2` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-rational |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | https://github.com/rust-num/num-traits |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/parking |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | https://github.com/Amanieu/parking_lot |
| `paste` | `1.0.15` | `MIT OR Apache-2.0` | https://github.com/dtolnay/paste |
| `pastey` | `0.1.1` | `MIT OR Apache-2.0` | https://github.com/as1100k/pastey |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url/ |
| `pico-args` | `0.5.0` | `MIT` | https://github.com/RazrFalcon/pico-args |
| `pin-project` | `1.2.0` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project |
| `pin-project-internal` | `1.2.0` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project |
| `pin-project-lite` | `0.2.19` | `Apache-2.0 OR MIT` | https://github.com/taiki-e/pin-project-lite |
| `pkg-config` | `0.3.34` | `MIT OR Apache-2.0` | https://github.com/rust-lang/pkg-config-rs |
| `png` | `0.18.1` | `MIT OR Apache-2.0` | https://github.com/image-rs/image-png |
| `pollster` | `0.4.0` | `Apache-2.0/MIT` | https://github.com/zesterer/pollster |
| `polycool` | `0.4.0` | `MIT OR Apache-2.0` | https://github.com/linebender/kurbo |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `ppmd-rust` | `1.6.0` | `CC0-1.0 OR MIT-0` | https://github.com/hasenbanck/ppmd-rust |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | https://github.com/cryptocorrosion/cryptocorrosion |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `profiling` | `1.0.18` | `MIT OR Apache-2.0` | https://github.com/aclysma/profiling |
| `profiling-procmacros` | `1.0.18` | `MIT OR Apache-2.0` | https://github.com/aclysma/profiling |
| `pxfm` | `0.2.4` | `BSD-3-Clause OR Apache-2.0` | https://github.com/awxkee/pxfm |
| `qoi` | `0.4.1` | `MIT/Apache-2.0` | https://github.com/aldanor/qoi-rust |
| `quick-error` | `2.0.1` | `MIT/Apache-2.0` | http://github.com/tailhook/quick-error |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `rand` | `0.9.5` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rand_core` | `0.9.5` | `MIT OR Apache-2.0` | https://github.com/rust-random/rand |
| `rav1e` | `0.8.1` | `BSD-2-Clause` | https://github.com/xiph/rav1e/ |
| `ravif` | `0.13.0` | `BSD-3-Clause` | https://github.com/kornelski/cavif-rs |
| `raw-window-handle` | `0.6.2` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/rust-windowing/raw-window-handle |
| `rayon` | `1.12.0` | `MIT OR Apache-2.0` | https://github.com/rayon-rs/rayon |
| `rayon-core` | `1.13.0` | `MIT OR Apache-2.0` | https://github.com/rayon-rs/rayon |
| `read-fonts` | `0.41.0` | `MIT OR Apache-2.0` | https://github.com/googlefonts/fontations |
| `ref-cast` | `1.0.27` | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `ref-cast-impl` | `1.0.27` | `MIT OR Apache-2.0` | https://github.com/dtolnay/ref-cast |
| `regex` | `1.13.2` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-automata` | `0.4.19` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `regex-syntax` | `0.8.12` | `MIT OR Apache-2.0` | https://github.com/rust-lang/regex |
| `resvg` | `0.49.0` | `Apache-2.0 OR MIT` | https://github.com/linebender/resvg |
| `rgb` | `0.8.53` | `MIT` | https://github.com/kornelski/rust-rgb |
| `roxmltree` | `0.21.3` | `MIT OR Apache-2.0` | https://github.com/RazrFalcon/roxmltree |
| `rusqlite` | `0.32.1` | `MIT` | https://github.com/rusqlite/rusqlite |
| `rustc_version` | `0.4.1` | `MIT OR Apache-2.0` | https://github.com/djc/rustc-version-rs |
| `rustc-demangle` | `0.1.28` | `MIT/Apache-2.0` | https://github.com/rust-lang/rustc-demangle |
| `rustc-hash` | `2.1.5` | `Apache-2.0 OR MIT` | https://github.com/rust-lang/rustc-hash |
| `rustversion` | `1.0.23` | `MIT OR Apache-2.0` | https://github.com/dtolnay/rustversion |
| `ryu` | `1.0.23` | `Apache-2.0 OR BSL-1.0` | https://github.com/dtolnay/ryu |
| `schemars` | `1.2.3` | `MIT` | https://github.com/GREsau/schemars |
| `schemars_derive` | `1.2.3` | `MIT` | https://github.com/GREsau/schemars |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | https://github.com/bluss/scopeguard |
| `seahash` | `4.1.0` | `MIT` | https://gitlab.redox-os.org/redox-os/seahash |
| `semver` | `1.0.28` | `MIT OR Apache-2.0` | https://github.com/dtolnay/semver |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive_internals` | `0.30.0` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `serde_spanned` | `1.1.3` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `serde_urlencoded` | `0.7.1` | `MIT/Apache-2.0` | https://github.com/nox/serde_urlencoded |
| `sevenz-rust2` | `0.20.2` | `Apache-2.0` | https://github.com/hasenbanck/sevenz-rust |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` | https://github.com/mitsuhiko/sha1-smol |
| `shlex` | `2.0.1` | `MIT OR Apache-2.0` | https://github.com/comex/rust-shlex |
| `simd_helpers` | `0.1.1` | `MIT` | https://github.com/lu-zero/simd_helpers |
| `simd-adler32` | `0.3.10` | `MIT` | https://github.com/mcountryman/simd-adler32 |
| `simdutf8` | `0.1.5` | `MIT OR Apache-2.0` | https://github.com/rusticstuff/simdutf8 |
| `simplecss` | `0.2.2` | `Apache-2.0 OR MIT` | https://github.com/linebender/simplecss |
| `siphasher` | `1.0.6` | `MIT OR Apache-2.0` | https://github.com/jedisct1/rust-siphash |
| `skrifa` | `0.44.0` | `MIT OR Apache-2.0` | https://github.com/googlefonts/fontations |
| `slab` | `0.4.12` | `MIT` | https://github.com/tokio-rs/slab |
| `slotmap` | `1.1.1` | `Zlib` | https://github.com/orlp/slotmap |
| `smallvec` | `1.16.7` | `MIT OR Apache-2.0` | https://github.com/smallvec/smallvec |
| `smol_str` | `0.3.7` | `MIT OR Apache-2.0` | https://github.com/rust-lang/rust-analyzer/tree/master/lib/smol_str |
| `spin` | `0.10.1` | `MIT` | https://github.com/mvdnes/spin-rs.git |
| `spin` | `0.9.9` | `MIT` | https://github.com/mvdnes/spin-rs.git |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | https://github.com/storyyeller/stable_deref_trait |
| `static_assertions` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/nvzqz/static-assertions-rs |
| `strict-num` | `0.1.1` | `MIT` | https://github.com/RazrFalcon/strict-num |
| `strum` | `0.28.0` | `MIT` | https://github.com/Peternator7/strum |
| `strum_macros` | `0.28.0` | `MIT` | https://github.com/Peternator7/strum |
| `svg_fmt` | `0.4.5` | `MIT/Apache-2.0` | https://github.com/nical/rust_debug |
| `svgtypes` | `0.16.2` | `Apache-2.0 OR MIT` | https://github.com/linebender/svgtypes |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `synstructure` | `0.14.0` | `MIT` | https://github.com/mystor/synstructure |
| `sysinfo` | `0.31.4` | `MIT` | https://github.com/GuillaumeGomez/sysinfo |
| `taffy` | `0.16.1` | `MIT` | https://github.com/DioxusLabs/taffy |
| `target-features` | `0.1.6` | `MIT OR Apache-2.0` | https://github.com/calebzulawski/target-features |
| `thiserror` | `2.0.24` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `thiserror-impl` | `2.0.24` | `MIT OR Apache-2.0` | https://github.com/dtolnay/thiserror |
| `tiff` | `0.11.3` | `MIT` | https://github.com/image-rs/image-tiff |
| `tiny-skia` | `0.12.0` | `BSD-3-Clause` | https://github.com/linebender/tiny-skia |
| `tiny-skia-path` | `0.12.0` | `BSD-3-Clause` | https://github.com/linebender/tiny-skia/tree/master/path |
| `tinystr` | `0.8.5` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/tinyvec |
| `toml` | `1.2.3+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_datetime` | `1.1.3+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_parser` | `1.1.7+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `toml_writer` | `1.2.0+spec-1.1.0` | `MIT OR Apache-2.0` | https://github.com/toml-rs/toml |
| `ttf-parser` | `0.25.1` | `MIT OR Apache-2.0` | https://github.com/harfbuzz/ttf-parser |
| `unicode-bidi` | `0.3.18` | `MIT OR Apache-2.0` | https://github.com/servo/unicode-bidi |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `unicode-script` | `0.5.9` | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-script |
| `unicode-segmentation` | `1.14.0` | `MIT OR Apache-2.0` | https://github.com/unicode-rs/unicode-segmentation |
| `unicode-vo` | `0.1.0` | `MIT/Apache-2.0` | https://github.com/RazrFalcon/unicode-vo |
| `url` | `2.5.9` | `MIT OR Apache-2.0` | https://github.com/servo/rust-url |
| `usvg` | `0.49.0` | `Apache-2.0 OR MIT` | https://github.com/linebender/resvg |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf_types |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | https://github.com/hsivonen/utf8_iter |
| `uuid` | `1.30.0` | `Apache-2.0 OR MIT` | https://github.com/uuid-rs/uuid |
| `v_frame` | `0.3.9` | `BSD-2-Clause` | https://github.com/rust-av/v_frame |
| `vcpkg` | `0.2.15` | `MIT/Apache-2.0` | https://github.com/mcgoo/vcpkg-rs |
| `version_check` | `0.9.5` | `MIT/Apache-2.0` | https://github.com/SergioBenitez/version_check |
| `vswhom` | `0.1.0` | `MIT` | https://github.com/nabijaczleweli/vswhom.rs |
| `vswhom-sys` | `0.1.3` | `MIT` | https://github.com/nabijaczleweli/vswhom-sys.rs |
| `waker-fn` | `1.2.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/waker-fn |
| `wasm-bindgen` | `0.2.131` | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen |
| `wasm-bindgen-macro` | `0.2.131` | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro |
| `wasm-bindgen-macro-support` | `0.2.131` | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support |
| `wasm-bindgen-shared` | `0.2.131` | `MIT OR Apache-2.0` | https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared |
| `web-time` | `1.1.0` | `MIT OR Apache-2.0` | https://github.com/daxpedda/web-time |
| `weezl` | `0.1.12` | `MIT OR Apache-2.0` | https://github.com/image-rs/weezl |
| `which` | `8.0.7` | `MIT` | https://github.com/harryfei/which-rs.git |
| `winapi` | `0.3.9` | `MIT/Apache-2.0` | https://github.com/retep998/winapi-rs |
| `windows` | `0.57.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows` | `0.61.3` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows` | `0.62.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows_x86_64_msvc` | `0.52.6` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-capture` | `1.5.0` | `MIT` | https://github.com/NiiightmareXD/windows-capture |
| `windows-collections` | `0.2.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-collections` | `0.3.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-core` | `0.57.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-core` | `0.61.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-core` | `0.62.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-future` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-future` | `0.3.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-implement` | `0.57.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-implement` | `0.60.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-interface` | `0.57.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-interface` | `0.59.3` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-link` | `0.1.3` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-numerics` | `0.2.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-numerics` | `0.3.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-registry` | `0.6.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-result` | `0.1.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-result` | `0.3.4` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-result` | `0.4.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-strings` | `0.4.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-strings` | `0.5.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-targets` | `0.52.6` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-threading` | `0.1.0` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-threading` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `winnow` | `1.0.5` | `MIT` | https://github.com/winnow-rs/winnow |
| `winreg` | `0.56.0` | `MIT` | https://github.com/gentoo90/winreg-rs |
| `writeable` | `0.6.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `xmlwriter` | `0.1.0` | `MIT` | https://github.com/RazrFalcon/xmlwriter |
| `y4m` | `0.8.0` | `MIT` | https://github.com/image-rs/y4m.git |
| `yoke` | `0.8.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zed-scap` | `0.3.0` | `MIT` | https://github.com/helmerapp/scap |
| `zerocopy` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerocopy-derive` | `0.8.66` | `BSD-2-Clause OR Apache-2.0 OR MIT` | https://github.com/google/zerocopy |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec` | `0.11.9` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | https://github.com/unicode-org/icu4x |
| `zlib-rs` | `0.6.10` | `Zlib` | https://github.com/trifectatechfoundation/zlib-rs |
| `zmij` | `1.0.23` | `MIT` | https://github.com/dtolnay/zmij |
| `zune-core` | `0.5.6` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/etemesi254/zune-image |
| `zune-inflate` | `0.2.56` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/etemesi254/zune-image/tree/dev/crates/zune-inflate |
| `zune-jpeg` | `0.5.19` | `MIT OR Apache-2.0 OR Zlib` | https://github.com/etemesi254/zune-image/tree/dev/crates/zune-jpeg |

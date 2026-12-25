# k-viewer

Windows 11 x64용 Rust + GPUI 한국어 소설 뷰어 (오픈소스, MIT).

## 현재 단계

- **M1 TXT 세로 흐름 완료** (명세 1.2 기준)
  - Rust 2024 워크스페이스 (`reader-core`, `formats`, `layout`, `store`, `apps/k-viewer`)
  - GPUI `=0.3.0` + `gpui_platform = "=0.3.0"` (`d3d11` + `DirectWrite`) 고정
  - **R03 다중 인코딩·스트리밍 TXT**: BOM → UTF-8 → UTF-16 휴리스틱 → CP949(`encoding_rs::EUC_KR`), 64 KiB 청크 디코딩, 희소 줄 색인, 읽기 전용 열기 및 수동 인코딩 전환
  - **R02 뷰포트 우선 한 쪽 보기**: 현재 화면만 조판(`layout_one_page`), 64페이지 캐시, `PageHistory` 앞/뒤/처음/끝 이동 및 진행률(`0%`–`100%`)
  - **R01 단일 파일 열기**: 시작 화면, `Ctrl+O` 파일 대화상자, 탐색기 드래그 앤 드롭(한글·공백 경로 지원), 오류/인코딩 경고 배너
  - 커스텀 타이틀바(CSD), 다크 테마 강조색(`#90CBB8`), 키보드/좌우 클릭(4px 드래그 제외)/휠 조작

## 빌드 및 실행 (Windows 11 x64)

필수 환경:
- Rust `1.101.0` (`x86_64-pc-windows-msvc`, `rustfmt`, `clippy`)
- Visual Studio 2022 Build Tools (`VCTools`) + Windows 11 SDK (`fxc.exe`)

```powershell
rustup show active-toolchain
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin k-viewer
& ".\target\release\k-viewer.exe" ".\tests\fixtures\한글 소설.txt"
```

M1 성능 벤치마크 모드:

```powershell
& ".\target\release\k-viewer.exe" --m1-bench ".\tests\fixtures\한글 소설.txt"
```

## 문서

- 개발 계획서: [plan/Rust GPUI 한국어 소설 뷰어 개발 계획서.md](plan/Rust%20GPUI%20한국어%20소설%20뷰어%20개발%20계획서.md)
- UI 시안: [plan/k-viewer UI 시안.html](plan/k-viewer%20UI%20시안.html)
- 진행 기록: [docs/progress.md](docs/progress.md)
- 기술 결정: [docs/decisions.md](docs/decisions.md)
- 성능·검증 기록: [docs/performance.md](docs/performance.md)

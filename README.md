# k-viewer

Windows 11 x64용 Rust + GPUI 한국어 소설 뷰어 (오픈소스, MIT).

## 현재 단계

- **M0 기술 검증 완료** (명세 1.2 기준)
  - Rust 2024 워크스페이스 (`reader-core`, `formats`, `layout`, `store`, `apps/k-viewer`)
  - GPUI `=0.3.0` + `gpui_platform = "=0.3.0"` (`d3d11` + `DirectWrite`) 고정
  - 커스텀 타이틀바(CSD) 드래그/최소화/최대화/닫기 연결
  - DirectWrite 한글 글꼴명 조회(`바탕`·`맑은 고딕` 정확 매칭 확인)
  - `layout` 크레이트와 동일한 `WindowTextSystem::shape_line` 측정기로 `letter_px` 자간 및 양쪽 정렬(`0.5em` 상한) 검증
  - BGRA 절차적 삽화 `RenderImage` 표시 및 T14 3테마(밝게·종이색·어둡게) 비교 스트립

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

자동 M0 진단 모드:

```powershell
& ".\target\release\k-viewer.exe" --m0-check ".\tests\fixtures\한글 소설.txt"
```

## 문서

- 개발 계획서: [plan/Rust GPUI 한국어 소설 뷰어 개발 계획서.md](plan/Rust%20GPUI%20한국어%20소설%20뷰어%20개발%20계획서.md)
- UI 시안: [plan/k-viewer UI 시안.html](plan/k-viewer%20UI%20시안.html)
- 진행 기록: [docs/progress.md](docs/progress.md)
- 기술 결정: [docs/decisions.md](docs/decisions.md)
- 성능·검증 기록: [docs/performance.md](docs/performance.md)

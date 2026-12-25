# k-viewer 진행 기록

## M0 기술 검증 (완료 · 2026-12-25)

### 완료한 항목
- 개발 환경 구축:
  - Rust `1.101.0-x86_64-pc-windows-msvc` (`rustfmt`, `clippy`) 설치 및 `rust-toolchain.toml` 고정
  - Visual Studio BuildTools 2022 (`17.14.47`, MSVC `14.44.35207`) 및 Windows 11 SDK (`10.0.26100.0\x64\fxc.exe`) 설치
- 워크스페이스 및 CI:
  - Git 저장소 초기화 (`main`), `.gitignore`, `Cargo.toml`, `Cargo.lock`, `.github/workflows/ci.yml`
  - 합성 한글 픽스처 `tests/fixtures/한글 소설.txt` 생성
- 크레이트 구현:
  - `crates/reader-core`: `SectionId`, `Anchor`(UTF-8 바이트 오프셋 + 문맥), R07 `Settings` 기본값, `Action`, `ThemeColors`, `parse_hex_color`
  - `crates/layout`: `TextMeasurer` 인터페이스, `WrapPolicy::Word`/`Grapheme`, `letter_px` 자간, `TextAlignment::Justify`(`0.5em` 공백 확장 상한, 마지막 줄 왼쪽 정렬), `HitMap`
  - `crates/formats`: 최소 UTF-8 TXT 로더 및 BOM/개행 정규화 (`normalize_text`)
  - `crates/store`: 포터블/일반 데이터 경로 판별 (`resolve_data_dir`), `settings.json` 로드 및 원자적 저장
  - `apps/k-viewer`: GPUI `0.3.0` + `gpui_platform_windows` (`d3d11` + `DirectWrite`) 앱, 커스텀 타이틀바(CSD), 한글 글꼴명 조회, `NovelCanvas` 커스텀 엘리먼트, BGRA `RenderImage` 삽화, T14 3테마 비교 스트립, `--m0-check` 진단 모드

### 실행한 명령과 결과
- `rustup show active-toolchain` → `1.101.0-x86_64-pc-windows-msvc` (종료 코드 `0`)
- `cargo fmt --all -- --check` → 통과 (종료 코드 `0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (종료 코드 `0`)
- `cargo test --workspace --locked` → 통과 (종료 코드 `0`, 총 11개 테스트 통과: `reader-core` 4, `layout` 5, `formats` 1, `store` 1)
- `cargo build --release --locked --bin k-viewer` → 통과 (종료 코드 `0`, `14.13 MiB`)
- `k-viewer.exe --m0-check ".\tests\fixtures\한글 소설.txt"` → 통과 (종료 코드 `0`, 상세 수치는 `docs/performance.md` 기록)

### 미확인·수동 확인 필요 항목
- T14 육안 가독성 확인 (밝게·종이색·어둡게 3테마 및 16/20/28px, 100/125/150/200% 배율 실제 화면 육안 확인)
- 멀티 모니터 DPI 이동 및 CSD 드래그/스냅/최대화 수동 조작 확인
- 1 MiB / 50 MiB TXT 및 100회 페이지 넘김 지연 측정 (M1/M2 대상)

### 실패 재현법
- 현재 알려진 실패 없음.

### 다음 한 가지 작업
- **M1 TXT 세로 흐름**: `R03` 다중 인코딩 판별(BOM, UTF-8, UTF-16 LE/BE, CP949 `encoding_rs`), 스트리밍 청크 디코더 및 희소 줄 색인, `R01` 단일 파일 열기, `R02` 한 쪽 보기·앞뒤 페이지 이동 구현 및 `T01`·`T02`·`T11` 검증.

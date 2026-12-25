# k-viewer 진행 기록

## M2 공통 조판과 위치 (완료 · 2026-12-26)

### 완료한 항목
- **M2.1 설정 UX 개선 (2026-12-26)**:
  - 즉시 적용·저장 모델로 전환 (바깥 클릭·`×`·`Esc`·`닫기` 시 변경 유지, 명시적 `되돌리기` 버튼으로 패널 열기 전 스냅샷 복구)
  - 설정 저장 슬롯 3개(`settings.json`의 `slots`: 저장·불러오기·삭제)
  - 설치된 Windows DirectWrite 전체 글꼴 열거·선택기(`추천 한글` / `전체 (N종)` 필터 + 굵기 `300`–`700` 선택 + 라이브 미리보기 글꼴 반영)
  - 계획서 `R02a`/`R07` 및 `docs/settings.schema.json` 동기화
- `crates/reader-core`: `Anchor` JSON 직렬화 및 `resolve_anchor_in_text`, `WindowState`, `wcag_contrast_ratio`, `natural_cmp`, `KeyCombo`/`KeyMap` 정규화 및 중복 키 충돌 검출
- `crates/store`:
  - `settings.rs`: R07 `settings.json` 로드/병합/원자적 저장(미지 필드 보존, 손상 파일 미덮어쓰기, 외부 변경 충돌 감지, 설정만 초기화 `T15`/`T19`)
  - `history.rs`: SQLite `history.sqlite3` (`books`, `paths`, `recent_folders`, `progress.raw_byte_offset_hint`, `bookmarks`, `pending`), 스트리밍 BLAKE3 해시, 이동/이름 변경 기록 연결 및 동일 경로 타 파일 격리(`T09`), 최근 파일·최근 폴더 각 최대 20개 및 개별 삭제(`T23`), 기록만 삭제(`T19`)
  - `state.rs` (`state.json`) 및 `folder.rs` (비재귀 자연 정렬 폴더 목록)
- `crates/layout`:
  - `should_use_spread`, `SpreadSlice`, `layout_spread_page` (홀수 끝 가짜 빈 쪽 없음 `T03`)
  - `layout_scroll_slice` (동일 조판 결과 연속 스크롤)
  - `extract_selected_text` / `selection_rects_for_lines` (양쪽 정렬 가상 공백 제외 선택·복사 `T22`)
  - `LayoutByteCache` (`12 MiB` LRU 바이트 상한)
- `apps/k-viewer` (모듈 분리: `ipc.rs`, `canvas.rs`, `panels.rs`, `main.rs`):
  - Windows Single Instance IPC(`CreateMutexW` + Named Pipe, `SingleInstanceGuard`를 `KViewerApp`이 소유하도록 수정해 2프로세스 핸드오프 **`20.3 ms`** 통과 `T21`)
  - 다중 탭(`BookTab`, 2권 이상일 때 34px 슬림 탭 바, 가운데 클릭/`×`/`Ctrl+W`/`Ctrl+Tab`/`Ctrl+Shift+Tab`)
  - 시작 화면(최근 파일·최근 폴더 각 목록과 개별 삭제) 및 Overlay 좌/우 패널(본문 비재배치, 바깥 클릭 닫기 `T23`)
  - 집중 모드(`F10`, 12px/600ms 오버레이) 및 전체 화면(`F11`, 독립 동작 `T18`)
  - 본문 드래그 선택(`> 4px`) + `Ctrl+C` 클립보드 복사(`T22`), 하단 진행률 시크바
  - `KeyMap` 기반 단축키 디스패치, 500ms 디바운스 위치 저장 및 창 닫기/탭 전환 즉시 저장
- `docs/settings.schema.json` 추가

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **28개** 테스트 통과: `formats` 5, `layout` 10, `reader-core` 7, `store` 5, `k-viewer` 1)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`15.65 MiB`**)
- `k-viewer.exe --m2-verify` (1 MiB 한글 TXT) → 통과 (`0`, `319.26 ms`, `57.82 MiB` WS)
- 실제 2프로세스 단일 인스턴스 IPC 테스트 (`T21`) → 통과 (`PrimaryAlive=True SecondaryExited=True SecondaryExitCode=0 HandoffMs=20.3`)

### 미확인·수동 확인 필요 항목
- 실제 GUI에서 두 쪽/스크롤 전환·드래그 복사·집중 모드 12px/600ms·시크바·외부 `settings.json` 편집 후 `다시 읽기` 수동 체험 확인
- `T04` 책갈피 항목은 M4에서 완료 예정, `T17`–`T20`의 EPUB/검색/ZIP 연계 항목은 M3–M5에서 추가 검증
- 설정 패널 내 개별 8종 색상 `#RRGGBB` 직접 입력 UI는 현재 `settings.json` 편집 + `다시 읽기`로 지원(후속 UI 보강 가능)

### 다음 한 가지 작업
- **M3 EPUB**: `R04` DRM 없는 가변형 EPUB 2·3 파서(`container.xml`, OPF, spine, NCX/nav, XHTML 공통 블록/인라인, 삽화, `#id`·각주 왕복 링크, ZIP 보안 한도 검사) 및 `T05`·`T06` 검증.

---

## M1 TXT 세로 흐름 (완료 · 2026-12-26 · 커밋 `fc0fc11`)
- 다중 인코딩/스트리밍 TXT, 뷰포트 우선 한 쪽 보기, 1 MiB 한글 TXT 벤치마크 통과.

## M0 기술 검증 (완료 · 2026-12-25 · 커밋 `6d4535e`)
- Rust `1.101.0`, VS 2022 Build Tools `17.14.47`, Windows 11 SDK `fxc.exe`, GPUI `=0.3.0` 고정 및 한글 렌더링 검증 완료.

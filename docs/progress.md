# k-viewer 진행 기록

## M1 TXT 세로 흐름 (완료 · 2026-12-26)

### 완료한 항목
- `crates/formats` (`R03`, `T01`, `T02`, `T10`):
  - `encoding_rs = "0.8.44"` 도입 (`EUC_KR`로 CP949 처리)
  - `detect_encoding`: BOM(`UTF-8`/`UTF-16 LE`/`UTF-16 BE`) → 엄격 `UTF-8` → 무BOM `UTF-16` NUL 분포 휴리스틱 → 한국어 우선 `CP949`
  - `load_txt` / `decode_txt_bytes`: 항상 읽기 전용(`File::open`), 64 KiB 스트리밍 청크, 청크 경계 멀티바이트 및 `\r\n` 분리 처리, 64행 간격 희소 `LineIndexEntry` 색인
  - 수동 인코딩 전환 시 원본 파일 미수정 검증(`T10`)
- `crates/layout` (`R02`, `T02`):
  - `layout_one_page`: 현재 화면 높이를 채우는 문단만 조판 (100k 자 단일 행은 8 KiB 접두사로 분할해 O(뷰포트) 유지, 전진 보장)
  - `PageHistory`: 확정 페이지 시작 오프셋 스택, 뒤로 가기/처음/리사이즈 앵커 유지, 빈 책 `0%` / 끝 `100%` 진행률 계산
  - `find_last_page_start`: `Ctrl+End`용 말미 64 KiB 창 기반 마지막 쪽 탐색
- `apps/k-viewer` (`R01`, `R02`, `T11`):
  - 어두운 테마 강조색을 `#90CBB8`로 분리해 대비 개선 (밝게 `#216755`, 종이색 `#276C60`)
  - 시작 화면, `Ctrl+O` OS 파일 대화상자(`prompt_for_paths`), 탐색기 드래그 앤 드롭(`ExternalPaths`), 상단 수동 인코딩 버튼(`UTF-8`/`CP949`/`UTF-16LE`/`UTF-16BE`)
  - 실패 시 기존 문서 유지 오류 배너, 불확실/대체문자 발생 시 비차단 인코딩 경고 배너, 빈 파일 안내
  - 동적 뷰포트 `PageCanvas` + 64페이지 캐시 + 글꼴/크기/정렬/리사이즈 시 현재 문장 앵커 유지
  - 키보드(`←`/`→`/`PageUp`/`PageDown`/`Space`/`↑`/`↓`/`Ctrl+Home`/`Ctrl+End`/`Ctrl+±`/`Ctrl+0`/`Esc`), 좌/우 클릭 영역(4px 드래그 제외), 휠/`Ctrl+휠`
  - `--m1-bench` 실측 벤치마크 모드

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`)
- `cargo test --workspace --locked` → 통과 (`0`, 총 18개 테스트 통과: `formats` 5, `layout` 8, `reader-core` 4, `store` 1)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, `12.70 MiB`)
- `k-viewer.exe --m1-bench` (임시 1 MiB 한글 UTF-8 TXT 및 `tests/fixtures/한글 소설.txt`) → 통과 (`0`, 상세 수치는 `docs/performance.md` 기록)

### 미확인·수동 확인 필요 항목
- T11 중 탐색기 실제 더블클릭/드래그 앤 드롭, Total Commander/Directory Opus 외부 경로 전달 수동 확인
- `cargo test` 시 `crates/reader-core/Cargo.toml`의 `serde_json`이 테스트 전용이라는 cargo 경고 1건(M2에서 `Anchor` JSON 직렬화 연결 시 해소 예정)

### 다음 한 가지 작업
- **M2 공통 조판과 위치**: 두 쪽(`Spread`)·연속 스크롤(`Scroll`), `R02a`–`R02c`·`R07` 설정 UI(Overlay 좌/우 패널·`settings.json` 저장/재로드), 탭 전환 + Windows Single Instance IPC(`D11`), 본문 드래그 선택·`Ctrl+C` 복사, 진행률 시크바, SQLite `history.sqlite3`(`books`, `paths`, `recent_folders`, `progress.raw_byte_offset_hint`, `bookmarks`, `pending`), 폴더 및 최근 파일·최근 폴더 구현.

---

## M0 기술 검증 (완료 · 2026-12-25 · 커밋 `6d4535e`)
- Rust `1.101.0`, VS 2022 Build Tools `17.14.47`, Windows 11 SDK `10.0.26100.0\x64\fxc.exe`, GPUI `=0.3.0` 고정 및 한글 글꼴·양쪽 정렬·BGRA 삽화 검증 완료.

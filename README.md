# k-viewer

Windows 11 x64용 Rust + GPUI 한국어 소설 뷰어 (오픈소스, MIT).

## 현재 단계

- **M5 한국어 편의 기능 완료** (명세 1.2 기준)
  - Rust 2024 워크스페이스 (`reader-core`, `formats`, `layout`, `store`, `apps/k-viewer`)
  - GPUI `=0.3.0` + `gpui_platform = "=0.3.0"` (`d3d11` + `DirectWrite`) 고정
  - **TXT 회차 자동 인식·ZIP 내부 TXT (`M5`, `R06`)**: ‘제 1장’, ‘제12화 귀환’, ‘003화’, ‘프롤로그’, ‘에필로그’, ‘외전 2’, 대칭 장식 괄호 및 영문 키워드 회차 추출(80자 초과·조사 결합·본문 문장·숫자 단독 줄 제외, 0건 시 `처음으로` 항목만 표시, 재탐색 시 저장 위치 불변), `settings.text.detect_chapters` 토글·좌측 `목차` 패널·`Ctrl+PageUp`/`Ctrl+PageDown` 이동, 폴더·열기·드래그 앤 드롭·IPC `.zip` 지원(내부 `.txt`만 표시, 중첩 `.zip` 차단, 단일 즉시 열기 / 다중 자연 정렬 선택 오버레이, UTF-8 플래그 우선 + CP949 한국어 파일명 후보 전환, 외부 ZIP BLAKE3 + 정규화 내부 경로 + 순번 `BookKey` 격리 저장, `T06` 보안 한도 재사용)
  - **검색·책갈피·TXT 정리 (`M4`, `R03`·`R05`)**: 한글 NFC 정규화 + 영문 대소문자 무시 청크 검색(원문 역매핑, 중복 제거, 백그라운드 비동기 실행 및 `session_id`/`query_id` 취소, 100건 단위 표시, 일치 강조, `F3`/`Shift+F3`), `EntityInputHandler` 기반 한글 IME 조합 안전 입력창(조합 중 Enter·독서 단축키 차단), SQLite 책갈피(`Ctrl+B`, `F2`/`Shift+F2`, 중복 방지, 삭제 즉시 되돌리기), TXT 연속 빈 줄 정리·강제 개행 연결(원본 비변경, 양방향 오프셋 매핑, 원문 보기 전환), 열기 실패 시 `다시 시도`/`다른 파일 열기` 복구
  - **EPUB 2·3 (`R04`)**: DRM 없는 가변형 EPUB(`container.xml` → OPF → manifest/spine, EPUB 2 NCX·EPUB 3 `nav` 목차, `linear=no` 순회 제외·링크 허용), XHTML 공통 블록/인라인(제목·문단·개행·목록·인용·강조·삽화·내부 링크), 비율 보존 삽화(`32 MiB` BGRA `RenderImage` LRU 캐시), 누락/차단 대체문, `#id`·상대 경로·각주 왕복(`Alt+←`, 최대 50개 이력)
  - **ZIP 공통 보안 한도**: 경로 이탈·절대 경로·드라이브 문자 거부, 항목 1만 개, 단일 항목 `128 MiB`, 전체 해제량 `512 MiB`, 디코딩 전 이미지 `2천만 픽셀`, 스크립트/외부 원격 리소스 차단, 깨진 컨테이너·암호화 본문·고정판형 구분 안내
  - **공통 조판(`layout`)**: 한 쪽(`Single`), 두 쪽(`Spread`, 열당 320px 미만 자동 한 쪽 전환, 홀수 끝 가짜 빈 쪽 없음), 연속 스크롤(`Scroll`), 양쪽 정렬(`0.5em` 상한, 제목·코드·캡션 비강제), `12 MiB` LRU 바이트 상한 캐시
  - **단일 창 탭 + Single Instance IPC(`D11`)**: Windows Named Mutex + Named Pipe IPC(`20.3 ms` 핸드오프), 탭 2개 이상일 때 슬림 탭 바(`+`, `×`, 가운데 클릭, `Ctrl+Tab`/`Ctrl+Shift+Tab`/`Ctrl+W`)
  - **Overlay 패널(`D8`)**: 좌측 탐색(`폴더`·`최근`·`목차`·`책갈피`·`검색`), 우측 설정(`서체·보기`·`색상`·`조작·문서`), 본문 재배치 없음
  - **본문 드래그 선택·복사(`Ctrl+C`)**: `HitMap` 기반 원문 UTF-8 선택(양쪽 정렬 가상 공백·삽화 자리표시자 제외)
  - **집중 모드(`F10`)·전체 화면(`F11`)·진행률 시크바**: 상/하 12px 진입 / 600ms 지연 오버레이
  - **설정·기록 분리(`R05`, `R07`)**: `settings.json`(+ `docs/settings.schema.json`, 미지 필드 보존, 손상 파일 미덮어쓰기, 즉시 적용·유지, 슬롯 3개), `state.json`, SQLite `history.sqlite3`(BLAKE3 해시, `recent_folders`, `bookmarks`, `raw_byte_offset_hint`)

## 빌드 및 실행 (Windows 11 x64)

```powershell
rustup show active-toolchain
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin k-viewer
& ".\target\release\k-viewer.exe" ".\tests\fixtures\한글 소설.txt"
```

M2 검증 모드:

```powershell
& ".\target\release\k-viewer.exe" --m2-verify ".\tests\fixtures\한글 소설.txt"
```

## 문서

- 개발 계획서: [plan/Rust GPUI 한국어 소설 뷰어 개발 계획서.md](plan/Rust%20GPUI%20한국어%20소설%20뷰어%20개발%20계획서.md)
- UI 시안: [plan/k-viewer UI 시안.html](plan/k-viewer%20UI%20시안.html)
- 설정 스키마: [docs/settings.schema.json](docs/settings.schema.json)
- 진행 기록: [docs/progress.md](docs/progress.md)
- 기술 결정: [docs/decisions.md](docs/decisions.md)
- 성능·검증 기록: [docs/performance.md](docs/performance.md)

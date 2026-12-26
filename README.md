# k-viewer v0.1.6

Windows 11 x64용 Rust + GPUI 한국어 소설 뷰어 (오픈소스, MIT License).

읽던 문장을 빠르게 열고, 긴 한글 글을 원하는 서체·정렬·테마로 끊김 없이 읽을 수 있도록 설계한 오프라인 데스크톱 뷰어입니다.

## 지원 범위

- **문서 형식**:
  - **TXT**: UTF-8(BOM 있음·없음), UTF-16 LE/BE, CP949(`EUC_KR`) 자동 판별·스트리밍 디코딩·수동 인코딩 재로드, 연속 빈 줄 정리·강제 개행 연결(원본 비변경, 원문 보기 전환), 회차 자동 인식(`제 1장`, `제12화 귀환`, `003화`, `프롤로그`, `에필로그`, `외전 2`, 대칭 괄호, 영문 키워드)
  - **EPUB 2·3**: DRM 없는 가변형 EPUB(`container.xml` → OPF → manifest/spine, NCX/nav 목차, `linear=no` 순회 제외·링크 허용), 공통 블록·인라인 스타일, 후리가나·루비(`<ruby>`/`<rt>`/`<rp>`), 비율 보존 삽화(`32 MiB` BGRA LRU 캐시), 누락/차단 대체문, `#id`·상대 경로·각주 왕복(`Alt+←`, 최대 50개)
  - **ZIP / 7Z 내부 TXT**: 내부 `.txt`만 표시, 중첩 압축(`.zip`/`.7z`/`.rar`) 차단, 단일 항목 즉시 열기 / 다중 항목 자연 정렬 선택 오버레이(`2화.txt < 10화.txt`), ZIP UTF-8 플래그 우선 + CP949 파일명 후보 전환, 외부 아카이브 BLAKE3 + 정규화 내부 경로 + 순번 `BookKey` 격리 저장 (`.7z`는 순수 Rust `sevenz-rust2` Apache-2.0, 암호화 차단)
  - **공통 보안 한도**: 디스크 미해제 메모리 처리, 경로 이탈·절대 경로·드라이브 문자 거부, 항목 10,000개, 단일 항목 `128 MiB`, 전체 해제량 `512 MiB`, 디코딩 전 이미지 `2천만 픽셀`, 스크립트 및 외부 URL 차단
- **보기 및 조작**:
  - 한 쪽 / 두 쪽(열당 320px 미만 자동 한 쪽 전환, 홀수 끝 가짜 빈 쪽 없음) / 연속 스크롤
  - 왼쪽 정렬 / 양쪽 정렬(`0.5em` 공백 확장 상한, 제목·코드·캡션 비강제)
  - 단일 창 탭 전환 + Windows Single Instance IPC(Named Mutex + Named Pipe)
  - 본문 드래그 선택(`4px` 초과) 및 무음 `Ctrl+C` 복사(양쪽 정렬 가상 공백·삽화 자리표시자 제외)
  - 한글 IME 조합 안전 본문 검색(우상단 플로팅 검색 바 + `[목록]` 확장 하이브리드 UI, NFC 정규화 + 영문 대소문자 무시, 청크 경계 중복 제거, 비동기 취소, 일치 강조, `100건` 단위 표시, `Enter`/`Shift+Enter` 순환, SQLite 최근 검색어 기록 ON/OFF·개별 삭제·일괄 삭제)
  - 책갈피(중복 방지, 삭제 즉시 되돌리기, `최신순`/`문서 위치순` 정렬, `F2`/`Shift+F2`)
  - 현재 폴더·아카이브 내 이전/다음 파일 바로 열기(`Alt+PageUp`/`Alt+PageDown`, 끝 화면 자동 넘김 옵션), 위치/줄 이동(`Ctrl+G`)
  - Overlay 좌·우 패널(본문 비재배치, 통합 `환경 설정` 4개 탭: `서체·보기` / `색상` / `조작·문서` / `단축키`), 일시 알림 하단 토스트(2.5초 자동 닫힘, 오류·경고·되돌리기는 상단 고정), 시작 동작 선택(`시작 화면 표시` / `마지막 파일 다시 열기`), 집중 모드(`F10`, 상/하 12px 진입 · 600ms 숨김), 전체 화면(`F11`), 진행률 시크바
  - 즉시 적용·유지 설정, 설정 저장 슬롯 3개(`slots`), 설치 글꼴 전체 선택기 + 굵기(300–700), 최근 파일·최근 폴더(각 최대 20개)
- **미지원(범위 밖)**: DRM 해제, 고정판형 EPUB, PDF·MOBI·만화, 자동 스크롤, 하이라이트·메모·내보내기, 계정·클라우드 동기화, AI 연동, TTS, 원본 파일 편집·삭제.

## 실행 방법 (일반 / 포터블)

1. `k-viewer-0.1.6-windows-x64.zip`을 원하는 폴더에 압축 해제합니다.
2. **일반 모드**: `k-viewer.exe`를 실행합니다. 설정과 기록은 `%LOCALAPPDATA%\k-viewer\`에 저장됩니다.
3. **포터블 모드**: `k-viewer.exe` 옆에 빈 파일 `portable.flag`를 만들면 실행 파일 옆 `data\` 폴더에 저장됩니다.
4. 파일 인자 실행 또는 탐색기 드래그 앤 드롭을 지원합니다.

```powershell
# 버전 확인
.\k-viewer.exe --version

# 파일 바로 열기
.\k-viewer.exe ".\samples\한글 소설.txt"

# 자동 검증 / 성능 측정 모드
.\k-viewer.exe --m2-verify ".\samples\한글 소설.txt"
.\k-viewer.exe --m6-bench ".\samples\한글 소설.txt"
```

> 참고: 표준 Windows 11 시스템 DLL과 `VCRUNTIME140.dll`만 참조합니다. 최소 설치 Windows 환경에서 `VCRUNTIME140.dll`이 없는 경우 Microsoft Visual C++ 2015–2022 Redistributable (x64)을 설치하세요.

## 기본 단축키 및 마우스

| 입력 | 동작 |
|---|---|
| `Ctrl+O` / `Ctrl+Shift+O` / `Ctrl+R` | 파일 열기 / 폴더 열기 / 최근 파일·폴더 |
| `Ctrl+C` | 선택한 본문 복사 |
| `Ctrl+W` / `Ctrl+Tab` / `Ctrl+Shift+Tab` | 현재 탭 닫기 / 다음 탭 / 이전 탭 |
| `←`, `PageUp`, `Shift+Space` / `→`, `PageDown`, `Space` | 이전 / 다음 화면 |
| `↑` / `↓`, 마우스 휠 / `Ctrl+휠` / `Shift+휠` / `Ctrl+Shift+휠` | 한 화면·행 이동, 글자 크기 `1px` / 행간 `0.1배` / 자간 `0.1px` 조절 |
| `Ctrl+Home` / `Ctrl+End` / `Ctrl+G` | 책의 처음 / 끝 / 위치·줄 이동 |
| `Ctrl+PageUp` / `Ctrl+PageDown` | 이전 / 다음 회차 또는 장 (TXT·EPUB 공통) |
| `Alt+PageUp` / `Alt+PageDown` | 이전 / 다음 파일 열기 (현재 폴더·아카이브 자연 정렬 순회) |
| `F2` / `Shift+F2` / `Ctrl+B` | 다음 책갈피 / 이전 책갈피 / 책갈피 전환 |
| `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` | 글자 크기 1px 증가 / 감소 / 20px 복원 |
| `1` / `2` / `3` | 한 쪽 / 두 쪽 / 연속 스크롤 |
| `Ctrl+F`, `F3`, `Shift+F3` | 검색 열기, 다음 일치, 이전 일치 |
| `Ctrl+T` / `Ctrl+,` | 목차 / 설정 |
| `F10` / `F11` / `Alt+←` / `Esc` | 집중 모드 / 전체 화면 / 이동 전 위치 복귀 / 닫기·취소 |
| 본문 왼쪽 절반 클릭 / 오른쪽 절반 클릭 | 이전 화면 / 다음 화면 (설정에서 변경·교환·해제 가능) |
| 본문 왼쪽 드래그(`4px` 초과) | 텍스트 선택 |

## 설정과 데이터 분리

- `settings.json` (스키마: [docs/settings.schema.json](docs/settings.schema.json), 전체 기본값: [docs/settings.default.json](docs/settings.default.json)): 보기·서체·테마·단축키·마우스·설정 슬롯 3개. 첫 실행 시 전체 기본 설정을 자동 생성하며, 미지 필드를 보존하고 문법 오류 파일은 덮어쓰지 않습니다.
- `state.json`: 창 크기와 열린 탭 세션 메타데이터(전체 화면 상태는 종료 시 해제).
- `history.sqlite3`: 파일 BLAKE3 해시(`zip:<outer_blake3>:<idx>:<path>` 포함), 진행 위치, 최근 파일·최근 폴더, 책갈피.
- `설정만 초기화`와 `독서 기록만 삭제`는 서로 영향을 주지 않습니다.

## 소스 빌드 및 패키징 (Windows 11 x64)

필수 도구: Rust `1.101.0-x86_64-pc-windows-msvc` (`rust-toolchain.toml` 고정, MSRV `1.85`), Visual Studio 2022 Build Tools (C++ MSVC), Windows 11 SDK (`fxc.exe`, `rc.exe`).

```powershell
rustup show active-toolchain
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin k-viewer

# 외부 라이선스 고지 재생성
pwsh -File scripts/generate-notices.ps1

# Windows x64 배포 ZIP + SHA256 생성 (dist/)
pwsh -File scripts/package-windows.ps1
```

## 라이선스 및 외부 고지

- 자체 코드: [MIT License](LICENSE)
- 외부 의존성 고지(Windows x64 빌드 그래프 344개 크레이트, 카피레프트 0건): [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

## 문서

- 개발 계획서: [plan/Rust GPUI 한국어 소설 뷰어 개발 계획서.md](plan/Rust%20GPUI%20한국어%20소설%20뷰어%20개발%20계획서.md)
- 진행 기록: [docs/progress.md](docs/progress.md)
- 검증표(`T01`–`T23`): [docs/verification.md](docs/verification.md)
- 성능·벤치마크 기록: [docs/performance.md](docs/performance.md)
- 기술 결정: [docs/decisions.md](docs/decisions.md)

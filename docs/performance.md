# k-viewer 성능 및 실기기 검증 기록

## 측정 환경
- OS: Microsoft Windows 11 Pro (`10.0.26300`, 64비트)
- GPU: NVIDIA GeForce RTX 5060 Ti (드라이버 `32.0.16.2140`)
- 디스플레이: `3840×2160`, `120Hz`, 배율 `150%` (`scale_factor = 1.50`)
- 빌드: `release` (`rustc 1.101.0-x86_64-pc-windows-msvc`, `gpui = "=0.3.0"`, `d3d11` + `DirectWrite`)

## v0.1.6 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `20.80 MiB` (`21,810,688 bytes`, `target\release\k-viewer.exe`)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.6-windows-x64.zip` (`8.09 MiB`, `8,484,956 bytes`)
- 패키지 SHA256: `680311d3c315225c908b26b2174c77bca83666043287921114980018aff11186`
- 깨끗한 포터블 스모크(`--instance kv-v016-clean-smoke2 --m2-verify`, `한글 소설.txt`): `startup_to_first_body_ms: 292.14 ms` (`wall_ms: 369.73 ms`, `exit=0`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인)

## v0.1.5 패치 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `20.76 MiB` (`21,768,192 bytes`, `target\release\k-viewer.exe`)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.5-windows-x64.zip` (`8.08 MiB`, `8,474,674 bytes`)
- 패키지 SHA256: `d9b8fd2dc0bdaabbd63faa63730e836798ddb2f8e7f3bdeb2d7d629bb1357315`
- 깨끗한 포터블 스모크(`--instance kv-v015-clean-smoke --m2-verify`, `한글 소설.txt`): `startup_to_first_body_ms: 325.14 ms` (`wall_ms: 402.67 ms`, `exit=0`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인)

## v0.1.4 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `20.75 MiB` (`21,760,512 bytes`, `target\release\k-viewer.exe`, `sevenz-rust2` 순수 Rust 7z 해제 포함)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.4-windows-x64.zip` (`8.08 MiB`, `8,474,846 bytes`)
- 패키지 SHA256: `a4731fe6272f3196d938fdf1416dd44989ec610d47cc65acc6bcb26b118cf074`
- 깨끗한 포터블 스모크(`--instance kv-v014-clean-smoke --m2-verify`, `한글 소설.txt`): `startup_to_first_body_ms: 263.55 ms` (`wall_ms: 337.53 ms`, `exit=0`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인)

## v0.1.3 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `20.09 MiB` (`21,061,632 bytes`, `target\release\k-viewer.exe`)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.3-windows-x64.zip` (`7.85 MiB`, `8,228,754 bytes`)
- 패키지 SHA256: `6e1f4e42f9ec9527cd01902078319fc68cf5b704705e8444e8c94abcc0a6c5b6`
- 깨끗한 포터블 스모크(`--instance kv-v013-clean-smoke --m2-verify`, `한글 소설.txt`): `startup_to_first_body_ms: 334.48 ms` (`wall_ms: 413.9 ms`, `exit=0`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인)

## v0.1.2 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `20.01 MiB` (`20,982,784 bytes`, `target\release\k-viewer.exe`)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.2-windows-x64.zip` (`7.84 MiB`, `8,217,782 bytes`)
- 패키지 SHA256: `9cc4a2338363ca8d77888d47e277e97f410d27542dd42886c2728c084c5e6d33`
- 깨끗한 포터블 스모크(`--instance kv-v012-clean-smoke --m2-verify`, `한글 소설.txt`): `startup_to_first_body_ms: 346.46 ms` (`wall_ms: 898.38 ms`, `exit=0`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인)

## v0.1.1 패키징 및 스모크 기록 (2026-12-26)
- 실행 파일 크기: `19.87 MiB` (`20,833,280 bytes`, `target\release\k-viewer.exe`, PE Subsystem = `2` `Windows GUI`, `.rsrc` 10종 아이콘 포함)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.1-windows-x64.zip` (`7.81 MiB`, `8,192,297 bytes`)
- 패키지 SHA256: `cc6bb4744583106bd4a46a441eb5ccf57fdc2c6eafe4d65506b3c13a5d4690c1`
- 스모크(`--m2-verify`): `한글 소설.txt` **`288.53 ms`** (`exit=0`, 커스텀 아이콘 PNG 로드 포함), `묵향 01권-cleaned.txt` (`673,477` UTF-8 bytes) **`282.64 ms`** (`exit=0`, 원본 해시 불변)

## M6 최종 릴리스 벤치마크 및 패키징 기록 (2026-12-26 · `b403dca` 재패키징)
- 실행 파일 크기: `18.51 MiB` (`19,407,872 bytes`, `target\release\k-viewer.exe`, PE Subsystem = `2` `Windows GUI`)
- 배포 ZIP 패키지: `dist/k-viewer-0.1.0-windows-x64.zip` (`7.21 MiB`, `7,565,140 bytes`)
- 패키지 SHA256: `4974820bfcc4877c0953376fedb51d4db0aedaa6f3a1c54cbdac976e75afa83b`
- 참고: 아래 1 MiB / 50 MiB / 100p 수치는 `f1b66d1` 측정값이며, `b403dca`(제어/안정성 수정 + zero-copy 렌더링 개선) 스모크 결과 `--m2-verify` (`한글 소설.txt`) **`290.47 ms`** (`exit=0`) 및 `--version` (`k-viewer 0.1.0`, `exit=0`)을 재확인했습니다.

### 1 MiB 한글 UTF-8 TXT (`1,048,757 bytes`, 예열 1회 + 10회 반복)

| 항목 | 실측값 | 목표 / 판정 |
|---|---:|---|
| 냉각/예열 1회 (`startup_to_first_body_ms` / `PeakWS`) | `315.82 ms` / `64.28 MiB` | 참고 열 |
| 10회 시작 중앙값 (`median`) | **`338.85 ms`** | `1,000 ms` 이내 (통과) |
| 10회 시작 최솟값 / p95·최댓값 | `314.08 ms` / `355.00 ms` | `1,000 ms` 이내 (통과) |
| 10회 최대 작업 집합 (`PeakWS`) / `PeakPriv` | **`65.23 MiB`** / `113.18 MiB` | `100 MiB` 이하 (통과) |
| 100페이지 넘김 미적중 (`p50` / `p95` / `max`) | `0.108` / **`0.187`** / `0.209 ms` | `p95 100 ms` 이내 (통과) |
| 100페이지 넘김 적중 (`p50` / `p95` / `max`) | `0.016` / **`0.019`** / `0.036 ms` | `p95 33 ms` 이내 (통과) |
| 조판 LRU 캐시 사용량 (`layout_cache_bytes`) | `3,569,092 B` (`3.40 MiB`) | 상한 `12 MiB` 이내 (통과) |

### 50 MiB 한글 UTF-8 TXT (`52,437,850 bytes`, 3회 반복), 1 MiB ZIP, IPC

| 항목 | 실측값 | 비고 / 판정 |
|---|---:|---|
| 50 MiB TXT 1회차 (`FirstBody` / `PeakWS` / `PeakPriv`) | `481.49 ms` / `157.58 MiB` / `200.50 MiB` | `txt_chapters_count=700`, `exit=0` |
| 50 MiB TXT 2회차 (`FirstBody` / `PeakWS` / `PeakPriv`) | `451.91 ms` / `157.29 MiB` / `200.15 MiB` | 메모리 누적 없음 |
| 50 MiB TXT 3회차 (`FirstBody` / `PeakWS` / `PeakPriv`) | `424.68 ms` / `156.56 MiB` / `198.66 MiB` | 100 MiB 목표는 일반 TXT 기준; 50 MiB는 원문 전체 인메모리 보유분 반영 |
| 1 MiB 단일 TXT `.zip` (`장편1m.zip`) | `336.47 ms` / `PeakWS 63.12 MiB` | `PeakPriv 111.54 MiB`, `txt_chapters_count=14` |
| 2프로세스 Single Instance IPC (`T21`) | **`35.6 ms`** | `PrimaryAlive=True`, `SecondaryExitCode=0` (통과) |
| 깨끗한 포터블 압축 해제 실행 (`--m2-verify`) | `340.58 ms` | `data\settings.json`·`history.sqlite3` 자동 생성 확인 |

> 참고: 합성 EPUB 3 스모크는 M3에서 `296.67 ms` / `PeakWS 61.81 MiB`로 확인했으며, M6에서는 `formats`의 EPUB/ZIP 자동 테스트 14건 전체 회귀 통과로 검증했습니다.

## M5 측정 결과 (`--m2-verify` TXT·단일 TXT ZIP 스모크, 2026-12-26)
- 실행 파일 크기: `18.47 MiB` (`target\release\k-viewer.exe`, bundled SQLite3 + `image` + TXT 회차 인식 + ZIP TXT 포함)

| 항목 | 실측값 | 목표 / 판정 |
|---|---:|---|
| `한글 소설.txt` 첫 본문 제출 (`startup_to_first_body_ms`) | `300.58 ms` | `1,000 ms` 이내 (통과) |
| `한글 소설.txt` 전체 벽시계 시간 (`WallMs`, 종료 포함) | `374.1 ms` | `txt_chapters_count=1` |
| 임시 단일 TXT `.zip` (`단편.txt`) 첫 본문 제출 | `296.60 ms` | 목록 없이 즉시 열기 (통과) |
| 임시 단일 TXT `.zip` 전체 벽시계 시간 (`WallMs`, 종료 포함) | `361.7 ms` | `txt_chapters_count=2`, `zip_entry=단편.txt` |

## M4 측정 결과 (`--m2-verify` TXT 스모크, 2026-12-26)
- 실행 파일 크기: `18.24 MiB` (`target\release\k-viewer.exe`, bundled SQLite3 + `image` + 검색/IME/책갈피/TXT 정리 포함)

| 항목 | 실측값 | 목표 / 판정 |
|---|---:|---|
| `한글 소설.txt` 첫 본문 제출 (`startup_to_first_body_ms`) | `265.63 ms` | `1,000 ms` 이내 (통과) |
| 전체 벽시계 시간 (`WallMs`, 종료 포함) | `336.0 ms` | — |
| 시작 화면 기준 최대 작업 집합 (`PeakWS`) | `54.23 MiB` | `100 MiB` 이하 (통과) |
| 시작 화면 기준 Private Bytes (`PeakPriv`) | `99.04 MiB` | 참고 열 |

## M3 측정 결과 (`--m2-verify` 합성 EPUB 3 스모크, 2026-12-26)
- 실행 파일 크기: `17.79 MiB` (`target\release\k-viewer.exe`, bundled SQLite3 + `image` png/jpeg/gif/webp 포함)

| 항목 | 실측값 | 목표 / 판정 |
|---|---:|---|
| 합성 EPUB 3 첫 본문 제출 (`startup_to_first_body_ms`) | `296.67 ms` | `1,000 ms` 이내 (통과) |
| 전체 벽시계 시간 (`WallMs`, 종료 포함) | `618.0 ms` | — |
| 최대 작업 집합 (`PeakWS`) | `61.81 MiB` | `100 MiB` 이하 (통과) |
| 최대 Private Bytes (`PeakPriv`) | `115.16 MiB` | 참고 열 |
| 파싱 결과 (`spine / toc / image_cache_bytes`) | `2 / 2 / 4 B` | 1×1 PNG BGRA 캐싱 확인 |

## M2 측정 결과 (`--m2-verify` 및 2프로세스 IPC, 2026-12-26)
- 실행 파일 크기: `15.65 MiB` (`target\release\k-viewer.exe`, bundled SQLite3 포함)

| 항목 | 실측값 | 목표 / 판정 |
|---|---:|---|
| 1 MiB 한글 TXT 첫 본문 제출 (`startup_to_first_body_ms`) | `319.26 ms` | `1,000 ms` 이내 (통과) |
| 전체 벽시계 시간 (`WallMs`, 종료 포함) | `627.1 ms` | — |
| 최대 작업 집합 (`PeakWS`) | `57.82 MiB` | `100 MiB` 이하 (통과) |
| 최대 Private Bytes (`PeakPriv`) | `89.39 MiB` | 참고 열 |
| 한 쪽 1페이지 끝 오프셋 / 두 쪽 1펼침 끝 오프셋 | `1,425 / 3,144` | `spread_has_right=true` |
| 2프로세스 Single Instance IPC 핸드오프 (`T21`) | `20.3 ms` | `SecondaryExitCode=0` (통과) |

## M1 측정 결과 (`--m1-bench`, 2026-12-26)
- 실행 파일 크기: `12.70 MiB`
- 1 MiB 한글 TXT 첫 본문 제출: 냉각 `301.63 ms` / 예열 `310.39 ms`
- 최대 작업 집합: `57.72–60.44 MiB` (`Private Bytes 93.29–96.07 MiB`)
- 페이지 넘김 미적중(100회): p50 `0.162–0.174 ms`, p95 `0.201–0.203 ms`, max `0.244 ms`
- 페이지 넘김 적중(100회): p50 / p95 / max `0.000 ms`

## M0 기준선 기록 (2026-12-25)
- 실행 파일 크기: `14.13 MiB`, 2프레임 도달 `753.88 ms` (냉각) / `367.50 ms` (예열), `PeakWS 82.78 MiB`
- DirectWrite 한글 글꼴(`바탕`, `맑은 고딕`): 설치 `393`종 중 정확 매칭(`exact_match=true`)

## 아직 측정하지 않은 항목
- `1080p / 100% / 60Hz` 내장 그래픽 기준선
- `50 MiB` 한글 TXT 시작/메모리 및 30초 대기 작업 집합
- 30초 연속 스크롤 프레임 간격(p95 `18ms` 이하, 50ms 초과 0회) 및 GPU 엔진 추적

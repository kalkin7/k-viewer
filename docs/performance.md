# k-viewer 성능 및 실기기 검증 기록

## 측정 환경
- OS: Microsoft Windows 11 Pro (`10.0.26300`, 64비트)
- GPU: NVIDIA GeForce RTX 5060 Ti (드라이버 `32.0.16.2140`)
- 디스플레이: `3840×2160`, `120Hz`, 배율 `150%` (`scale_factor = 1.50`)
- 빌드: `release` (`rustc 1.101.0-x86_64-pc-windows-msvc`, `gpui = "=0.3.0"`, `d3d11` + `DirectWrite`)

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

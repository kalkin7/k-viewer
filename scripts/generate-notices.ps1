# Generates THIRD_PARTY_NOTICES.md deterministically from Cargo.lock via cargo metadata.
param(
    [string]$TargetPlatform = "x86_64-pc-windows-msvc",
    [string]$OutFile = "THIRD_PARTY_NOTICES.md"
)

$ErrorActionPreference = "Stop"

$metaJson = cargo metadata --format-version 1 --locked --filter-platform $TargetPlatform
if ($LASTEXITCODE -ne 0) {
    throw "cargo metadata failed with exit code $LASTEXITCODE"
}

$meta = $metaJson | ConvertFrom-Json
$pkgs = $meta.packages |
    Where-Object { $null -ne $_.source } |
    Sort-Object name, version -Unique

$licenseGroups = $pkgs |
    Group-Object { if ($_.license) { $_.license } else { "Unspecified" } } |
    Sort-Object @{ Expression = "Count"; Descending = $true }, @{ Expression = "Name"; Ascending = $true }

$copyleftHits = $pkgs | Where-Object {
    $_.license -and (
        $_.license -match '(^|[^A-Za-z])(GPL|LGPL|AGPL|SSPL)([^A-Za-z]|$)'
    )
}

$directDeps = @(
    @{ Name = "gpui"; Note = "Windows D3D11/DirectWrite UI 프레임워크 (고정 버전 =0.3.0)" },
    @{ Name = "gpui_platform"; Note = "GPUI 플랫폼 어댑터 (고정 버전 =0.3.0)" },
    @{ Name = "encoding_rs"; Note = "UTF-8/UTF-16/CP949(EUC_KR) 스트리밍 텍스트 디코딩" },
    @{ Name = "rusqlite"; Note = "SQLite3 Rust 바인딩 (bundled SQLite는 Public Domain)" },
    @{ Name = "blake3"; Note = "BookKey 파일 식별용 스트리밍 BLAKE3 해시" },
    @{ Name = "flate2"; Note = "ZIP/EPUB Deflate 해제 (Pure Rust/zlib 호환)" },
    @{ Name = "crc32fast"; Note = "ZIP 항목 CRC32 무결성 검증" },
    @{ Name = "roxmltree"; Note = "EPUB container.xml/OPF/NCX/XHTML XML 파서" },
    @{ Name = "image"; Note = "EPUB 삽화 디코딩 (png, jpeg, gif, webp)" },
    @{ Name = "unicode-segmentation"; Note = "확장 자소 클러스터 경계 분할" },
    @{ Name = "serde"; Note = "설정/상태 JSON 직렬화 및 역직렬화" },
    @{ Name = "serde_json"; Note = "settings.json / state.json 처리" },
    @{ Name = "thiserror"; Note = "구조화된 도메인 오류 타입" },
    @{ Name = "percent-encoding"; Note = "EPUB 내부 경로 퍼센트 디코딩" },
    @{ Name = "sevenz-rust2"; Note = "순수 Rust 7z 아카이브 내부 TXT 해제 (Apache-2.0)" },
    @{ Name = "windows-sys"; Note = "Windows Single Instance Mutex/Named Pipe IPC 바인딩" }
)

$sb = [System.Text.StringBuilder]::new()
[void]$sb.AppendLine("# k-viewer Third-Party Notices")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("이 문서는 ``scripts/generate-notices.ps1``로 ``Cargo.lock`` 기반 ``cargo metadata``에서 자동 생성됩니다.")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("- 프로젝트 버전: ``0.1.5``")
[void]$sb.AppendLine("- 대상 플랫폼: ``$TargetPlatform``")
[void]$sb.AppendLine("- 외부 크레이트 수: **$($pkgs.Count)개**")
[void]$sb.AppendLine("- 카피레프트(GPL/LGPL/AGPL/SSPL) 감지: **$($copyleftHits.Count)건**")
[void]$sb.AppendLine("- 자체 코드 라이선스: MIT License ([LICENSE](LICENSE))")
[void]$sb.AppendLine("- 번들 SQLite3: ``rusqlite``(``bundled``)를 통해 포함된 SQLite C 소스는 Public Domain입니다.")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("## 주요 직접 의존성")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("| 크레이트 | 버전 | 라이선스 | 용도 |")
[void]$sb.AppendLine("|---|---|---|---|")
foreach ($d in $directDeps) {
    $found = $pkgs | Where-Object { $_.name -eq $d.Name } | Select-Object -First 1
    if ($null -ne $found) {
        $lic = if ($found.license) { $found.license } else { "Unspecified" }
        [void]$sb.AppendLine("| ``$($found.name)`` | ``$($found.version)`` | ``$lic`` | $($d.Note) |")
    }
}

[void]$sb.AppendLine("")
[void]$sb.AppendLine("## 라이선스 분포 요약")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("| 라이선스 표현식 | 크레이트 수 |")
[void]$sb.AppendLine("|---|---:|")
foreach ($g in $licenseGroups) {
    [void]$sb.AppendLine("| ``$($g.Name)`` | $($g.Count) |")
}

[void]$sb.AppendLine("")
[void]$sb.AppendLine("## 주요 퍼미시브 라이선스 고지")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("아래 외부 크레이트는 모두 MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, Zlib, Unicode-3.0, CC0-1.0, Unlicense, 0BSD, BSL-1.0 등 허용적(permissive) 라이선스로 배포됩니다. 각 이중/삼중 라이선스(``OR``) 크레이트는 사용 조건에 따라 MIT 또는 Apache-2.0 등 호환 조건을 선택하여 사용할 수 있습니다. 원본 저작권 고지 및 라이선스 전문은 각 크레이트 저장소 및 Cargo 패키지 원본에 포함됩니다.")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("- **MIT**: 저작권 표시 및 허가 고지를 모든 사본 또는 중요한 부분에 포함해야 합니다.")
[void]$sb.AppendLine("- **Apache-2.0**: 라이선스 사본, 저작권/특허 고지 및 수정 사항 안내를 유지해야 합니다.")
[void]$sb.AppendLine("- **BSD-2-Clause / BSD-3-Clause**: 재배포 시 저작권 표시 및 보증 부인 문구를 유지해야 합니다.")
[void]$sb.AppendLine("- **Unicode-3.0**: Unicode 데이터·소프트웨어 고지문을 유지해야 합니다.")
[void]$sb.AppendLine("- **Zlib**: 원본 출처 왜곡 금지 및 라이선스 고지를 유지해야 합니다.")
[void]$sb.AppendLine("- **SQLite (Public Domain)**: ``rusqlite`` bundled 빌드에 포함된 SQLite는 퍼블릭 도메인입니다.")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("## 전체 외부 크레이트 목록 ($($pkgs.Count)개)")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("| Crate | Version | License | Repository |")
[void]$sb.AppendLine("|---|---|---|---|")
foreach ($p in $pkgs) {
    $lic = if ($p.license) { $p.license } else { "Unspecified" }
    $repo = if ($p.repository) { $p.repository } else { "-" }
    [void]$sb.AppendLine("| ``$($p.name)`` | ``$($p.version)`` | ``$lic`` | $repo |")
}

[System.IO.File]::WriteAllText(
    (Join-Path (Get-Location) $OutFile),
    $sb.ToString(),
    [System.Text.UTF8Encoding]::new($false)
)
Write-Output "Generated $OutFile ($($pkgs.Count) crates, copyleft=$($copyleftHits.Count))"

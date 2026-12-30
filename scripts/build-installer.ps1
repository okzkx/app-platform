[CmdletBinding()]
param(
  [string]$Version = '',
  [string]$OutDir = '',
  [string]$Repo = 'okzkx/app-platform',
  [switch]$SkipFrontend,
  [switch]$SkipCli
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot

function Ensure-X64Toolchain {
  if (-not [string]::IsNullOrWhiteSpace($env:RUSTUP_TOOLCHAIN)) {
    Write-Host "[打包] 使用已指定的 Rust 工具链：$env:RUSTUP_TOOLCHAIN"
    return
  }
  $rustup = Get-Command rustup -ErrorAction SilentlyContinue
  if (-not $rustup) { return }
  $prevEap = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  $active = (& rustup show active-toolchain 2>$null) -join ' '
  $installed = (& rustup toolchain list 2>$null) -join "`n"
  $ErrorActionPreference = $prevEap
  if ($active -match 'i686') {
    if ($installed -match 'stable-x86_64-pc-windows-msvc') {
      $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
      Write-Host "[打包] 检测到默认工具链为 32 位（i686），已自动切换至 $env:RUSTUP_TOOLCHAIN"
    } else {
      throw '当前默认 Rust 工具链为 i686，且未安装 stable-x86_64-pc-windows-msvc；请先运行 rustup toolchain install stable-x86_64-pc-windows-msvc'
    }
  }
}

function Test-FileLocked([string]$FilePath) {
  if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) { return $false }
  try {
    $fs = [System.IO.File]::Open($FilePath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None)
    $fs.Close(); $fs.Dispose()
    return $false
  } catch {
    return $true
  }
}

function Evacuate-LockedBinary([string]$ReleaseDir, [string]$ExeName) {
  if (-not (Test-Path -LiteralPath $ReleaseDir)) { return }
  Get-ChildItem -LiteralPath $ReleaseDir -Filter "$ExeName.old*" -File -ErrorAction SilentlyContinue | ForEach-Object {
    try { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction Stop } catch {}
  }
  $exePath = Join-Path $ReleaseDir $ExeName
  if (Test-FileLocked $exePath) {
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
    $backup = "$exePath.old.$stamp"
    Write-Host "[打包] 检测到 $ExeName 正在运行被锁，安全同盘更名避让至 $(Split-Path -Leaf $backup)"
    Move-Item -LiteralPath $exePath -Destination $backup -Force
  }
}

Push-Location $repoRoot
try {
  Ensure-X64Toolchain

  $tauriConfPath = Join-Path $repoRoot 'src-tauri\tauri.conf.json'
  $tauriConf = Get-Content -LiteralPath $tauriConfPath -Raw -Encoding UTF8 | ConvertFrom-Json
  if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = [string]$tauriConf.version
  } else {
    $Version = $Version.Trim().TrimStart('v', 'V')
  }

  if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $repoRoot "target\release-dist\v$Version"
  }

  Write-Host "[打包] 1/6 校验版本号一致性、NSIS 规范与架构边界 (v$Version)..."
  & node scripts/release.mjs verify "v$Version"
  if ($LASTEXITCODE -ne 0) { throw "版本号与发版规范校验失败 (exit=$LASTEXITCODE)" }

  & npm run check:arch
  if ($LASTEXITCODE -ne 0) { throw "架构红线检查失败 (exit=$LASTEXITCODE)" }

  $releaseDir = Join-Path $repoRoot 'target\release'
  Evacuate-LockedBinary -ReleaseDir $releaseDir -ExeName 'app-platform.exe'
  Evacuate-LockedBinary -ReleaseDir $releaseDir -ExeName 'app-platform-cli.exe'

  if (-not $SkipFrontend) {
    Write-Host '[打包] 2/6 构建前端生产包 (npm run build)...'
    & npm run build
    if ($LASTEXITCODE -ne 0) { throw "前端构建失败 (exit=$LASTEXITCODE)" }
  } else {
    Write-Host '[打包] 2/6 跳过前端构建 (-SkipFrontend)。'
  }

  Write-Host '[打包] 3/6 编译 Windows x64 简体中文双模式 NSIS 安装包 (tauri build --bundles nsis)...'
  & npx tauri build --bundles nsis
  if ($LASTEXITCODE -ne 0) { throw "Tauri NSIS 安装包构建失败 (exit=$LASTEXITCODE)" }

  if (-not $SkipCli) {
    Write-Host '[打包] 4/6 编译纯 Rust 无头 CLI (app-platform-cli)...'
    & cargo build --release --bin app-platform-cli
    if ($LASTEXITCODE -ne 0) { throw "无头 CLI 编译失败 (exit=$LASTEXITCODE)" }
  } else {
    Write-Host '[打包] 4/6 跳过无头 CLI 编译 (-SkipCli)。'
  }

  Write-Host '[打包] 5/6 核验生成的 NSIS 脚本（用户/系统双模式 + 简体中文）并归档产物...'
  $nsisScriptDir = Join-Path $repoRoot 'target\release\nsis'
  $nsiFiles = @()
  if (Test-Path -LiteralPath $nsisScriptDir) {
    $nsiFiles = @(Get-ChildItem -LiteralPath $nsisScriptDir -Filter '*.nsi' -Recurse -File)
  }
  if ($nsiFiles.Count -gt 0) {
    $nsiContent = Get-Content -LiteralPath $nsiFiles[0].FullName -Raw -Encoding UTF8
    if ($nsiContent -notmatch 'SimpChinese') {
      throw "生成的 NSIS 脚本未包含简体中文语言配置：$($nsiFiles[0].FullName)"
    }
    if ($nsiContent -notmatch 'MULTIUSER_INSTALLMODE_INSTDIR|INSTALLMODE|perUser|currentUser|allUsers|MultiUser') {
      throw "生成的 NSIS 脚本未检测到用户/系统双模式安装逻辑：$($nsiFiles[0].FullName)"
    }
    Write-Host "[打包] NSIS 脚本核验通过：$($nsiFiles[0].FullName)"
  }

  $nsisOutDir = Join-Path $repoRoot 'target\release\bundle\nsis'
  if (-not (Test-Path -LiteralPath $nsisOutDir)) {
    throw "未找到 Tauri NSIS 输出目录：$nsisOutDir"
  }
  $setupExe = Get-ChildItem -LiteralPath $nsisOutDir -Filter "*_${Version}_*-setup.exe" -File |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $setupExe) {
    $setupExe = Get-ChildItem -LiteralPath $nsisOutDir -Filter '*-setup.exe' -File |
      Sort-Object LastWriteTime -Descending | Select-Object -First 1
  }
  if (-not $setupExe) {
    throw "未在 $nsisOutDir 找到生成的 *-setup.exe 安装包"
  }

  $portableSrc = Join-Path $releaseDir 'app-platform.exe'
  if (-not (Test-Path -LiteralPath $portableSrc -PathType Leaf)) {
    throw "未找到主程序可执行文件：$portableSrc"
  }

  if (Test-Path -LiteralPath $OutDir) {
    Remove-Item -LiteralPath $OutDir -Recurse -Force
  }
  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

  $stagedSetup = Join-Path $OutDir "app-platform_${Version}_x64-setup.exe"
  $stagedPortable = Join-Path $OutDir "app-platform_${Version}_x64.exe"
  Copy-Item -LiteralPath $setupExe.FullName -Destination $stagedSetup -Force
  Copy-Item -LiteralPath $portableSrc -Destination $stagedPortable -Force

  $cliSrc = Join-Path $releaseDir 'app-platform-cli.exe'
  if (-not $SkipCli -and (Test-Path -LiteralPath $cliSrc -PathType Leaf)) {
    Copy-Item -LiteralPath $cliSrc -Destination (Join-Path $OutDir 'app-platform-cli.exe') -Force
  }

  Write-Host '[打包] 6/6 生成更新清单（latest.json / beta.json）、SHA256SUMS.txt 与发版说明...'
  & node scripts/release.mjs manifest $Version $OutDir --repo $Repo
  if ($LASTEXITCODE -ne 0) { throw "更新清单与校验和生成失败 (exit=$LASTEXITCODE)" }

  Write-Host ''
  Write-Host "[打包完成] 归档目录：$OutDir"
  Get-ChildItem -LiteralPath $OutDir -File | Sort-Object Name | ForEach-Object {
    $mb = [Math]::Round($_.Length / 1MB, 2)
    Write-Host ("  - {0,-38} {1,7:N2} MiB" -f $_.Name, $mb)
  }
} finally {
  Pop-Location
}

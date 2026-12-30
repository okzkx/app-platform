[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)]
  [string]$Version,
  [string]$Repo = 'okzkx/app-platform',
  [string]$DistDir = '',
  [string]$TokenFile = '',
  [switch]$Draft,
  [switch]$SkipTagPush,
  [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot

$cleanVer = $Version.Trim().TrimStart('v', 'V')
if ($cleanVer -notmatch '^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$') {
  throw "无效的 SemVer 版本号：$Version（示例：0.2.0 或 0.3.0-beta.1）"
}
$isPrerelease = $cleanVer.Contains('-')
$tag = "v$cleanVer"

if ([string]::IsNullOrWhiteSpace($DistDir)) {
  $DistDir = Join-Path $repoRoot "target\release-dist\$tag"
}
if ([string]::IsNullOrWhiteSpace($TokenFile)) {
  $TokenFile = Join-Path $repoRoot '.env.release'
}

function Resolve-ProjectToken([string]$EnvFilePath) {
  if (-not [string]::IsNullOrWhiteSpace($env:APP_PLATFORM_RELEASE_TOKEN)) {
    return @{ Token = $env:APP_PLATFORM_RELEASE_TOKEN.Trim(); Source = '环境变量 APP_PLATFORM_RELEASE_TOKEN' }
  }
  if (Test-Path -LiteralPath $EnvFilePath -PathType Leaf) {
    $lines = Get-Content -LiteralPath $EnvFilePath -Encoding UTF8
    foreach ($line in $lines) {
      $trim = $line.Trim()
      if ([string]::IsNullOrWhiteSpace($trim) -or $trim.StartsWith('#')) { continue }
      if ($trim -match '^(?:export\s+)?(APP_PLATFORM_RELEASE_TOKEN|GITHUB_TOKEN|GH_TOKEN)\s*=\s*(.+)$') {
        $val = $Matches[2].Trim()
        if (($val.StartsWith('"') -and $val.EndsWith('"')) -or ($val.StartsWith("'") -and $val.EndsWith("'"))) {
          $val = $val.Substring(1, $val.Length - 2)
        }
        $val = $val.Trim()
        if (-not [string]::IsNullOrWhiteSpace($val)) {
          return @{ Token = $val; Source = "项目令牌文件 $(Split-Path -Leaf $EnvFilePath) ($($Matches[1]))" }
        }
      }
    }
  }
  if (-not [string]::IsNullOrWhiteSpace($env:GITHUB_TOKEN)) {
    return @{ Token = $env:GITHUB_TOKEN.Trim(); Source = '环境变量 GITHUB_TOKEN' }
  }
  if (-not [string]::IsNullOrWhiteSpace($env:GH_TOKEN)) {
    return @{ Token = $env:GH_TOKEN.Trim(); Source = '环境变量 GH_TOKEN' }
  }
  $ghCmd = Get-Command gh -ErrorAction SilentlyContinue
  if ($ghCmd) {
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & gh auth status 1>$null 2>$null
    $ghOk = ($LASTEXITCODE -eq 0)
    $ErrorActionPreference = $prevEap
    if ($ghOk) {
      return @{ Token = $null; Source = '本机 gh CLI 已登录凭据' }
    }
  }
  throw "未检测到可用的项目发布令牌！请复制 .env.release.example 为 .env.release 并填入 APP_PLATFORM_RELEASE_TOKEN，或设置同名环境变量，或先运行 gh auth login。"
}

function Verify-StagedChecksums([string]$Dir) {
  $sumsFile = Join-Path $Dir 'SHA256SUMS.txt'
  if (-not (Test-Path -LiteralPath $sumsFile -PathType Leaf)) {
    throw "缺少校验和清单：$sumsFile"
  }
  $lines = Get-Content -LiteralPath $sumsFile -Encoding UTF8 | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
  if ($lines.Count -eq 0) {
    throw "SHA256SUMS.txt 内容为空"
  }
  foreach ($line in $lines) {
    if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
      $expected = $Matches[1].ToLowerInvariant()
      $name = $Matches[2].Trim()
      $full = Join-Path $Dir $name
      if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
        throw "SHA256SUMS.txt 声明的产物缺失：$full"
      }
      $actual = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLowerInvariant()
      if ($actual -ne $expected) {
        throw "产物校验和不一致：$name（期望 $expected，实际 $actual）"
      }
    }
  }
}

$gh = Get-Command gh -ErrorAction SilentlyContinue
if (-not $gh) {
  throw '未检测到 gh CLI，请先安装 GitHub CLI（https://cli.github.com/）'
}

if (-not (Test-Path -LiteralPath $DistDir -PathType Container)) {
  throw "未找到待发布产物目录：$DistDir（请先运行 scripts/build-installer.ps1 -Version $cleanVer）"
}

$manifestName = if ($isPrerelease) { 'beta.json' } else { 'latest.json' }
$requiredAssets = @(
  (Join-Path $DistDir "app-platform_${cleanVer}_x64-setup.exe"),
  (Join-Path $DistDir "app-platform_${cleanVer}_x64.exe"),
  (Join-Path $DistDir $manifestName),
  (Join-Path $DistDir 'SHA256SUMS.txt')
)
$optionalCli = Join-Path $DistDir 'app-platform-cli.exe'
$notesFile = Join-Path $DistDir 'release-notes.md'

foreach ($f in $requiredAssets) {
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) {
    throw "缺少必传发布资产：$f"
  }
}
if (-not (Test-Path -LiteralPath $notesFile -PathType Leaf)) {
  throw "缺少发版说明文件：$notesFile"
}

Verify-StagedChecksums -Dir $DistDir

$uploadFiles = @($requiredAssets)
if (Test-Path -LiteralPath $optionalCli -PathType Leaf) {
  $uploadFiles += $optionalCli
}

$tokenInfo = Resolve-ProjectToken -EnvFilePath $TokenFile
Write-Host "[发布] 目标仓库：$Repo"
Write-Host "[发布] 版本标签：$tag（通道：$(if ($isPrerelease) { 'beta / prerelease' } else { 'stable / latest' })）"
Write-Host "[发布] 凭据来源：$($tokenInfo.Source)"
Write-Host '[发布] 待上传资产（已通过 SHA-256 复验）：'
foreach ($u in $uploadFiles) {
  $sizeMb = [Math]::Round((Get-Item -LiteralPath $u).Length / 1MB, 2)
  Write-Host ("  - {0,-38} {1,7:N2} MiB" -f (Split-Path -Leaf $u), $sizeMb)
}

if ($DryRun) {
  Write-Host '[发布] DryRun 演练完成（未推送标签，未修改远端 Release）。'
  exit 0
}

$prevGhToken = $env:GH_TOKEN
Push-Location $repoRoot
try {
  if ($null -ne $tokenInfo.Token) {
    $env:GH_TOKEN = $tokenInfo.Token
  }

  # 1. 创建并推送附注标签（严禁无感篡改指向旧提交的既有标签）
  $headSha = (& git rev-parse HEAD).Trim()
  $hasLocalTag = (& git tag -l $tag).Trim()
  if (-not [string]::IsNullOrWhiteSpace($hasLocalTag)) {
    $existingTagSha = (& git rev-list -n 1 $tag).Trim()
    if ($existingTagSha -ne $headSha) {
      throw "本地标签 $tag 已存在且指向提交 $existingTagSha（与当前 HEAD $headSha 不一致），为防止误覆盖已中止。"
    }
    Write-Host "[发布] 本地标签 $tag 已指向当前 HEAD（$($headSha.Substring(0, 7))），直接复用。"
  } else {
    $tagMsgFile = Join-Path $env:TEMP "ap-tag-$cleanVer.txt"
    [System.IO.File]::WriteAllText($tagMsgFile, "Release $tag`n", [System.Text.UTF8Encoding]::new($false))
    try {
      & git tag -a $tag -F $tagMsgFile
      if ($LASTEXITCODE -ne 0) { throw "创建 Git 附注标签 $tag 失败" }
    } finally {
      Remove-Item -LiteralPath $tagMsgFile -Force -ErrorAction SilentlyContinue
    }
    Write-Host "[发布] 已创建附注标签 $tag -> $($headSha.Substring(0, 7))"
  }

  if (-not $SkipTagPush) {
    Write-Host "[发布] 正在推送标签 $tag 至 origin..."
    $pushed = $false
    if ($null -ne $tokenInfo.Token) {
      # 优先使用项目令牌执行一次性的内存鉴权推送，绝不写入 .git/config
      $basic = [Convert]::ToBase64String([System.Text.Encoding]::ASCII.GetBytes("x-access-token:$($tokenInfo.Token)"))
      & git -c "http.extraHeader=AUTHORIZATION: basic $basic" push origin $tag
      if ($LASTEXITCODE -eq 0) { $pushed = $true }
    }
    if (-not $pushed) {
      & git push origin $tag
      if ($LASTEXITCODE -ne 0) { throw "推送标签 $tag 到远端 origin 失败" }
    }
  }

  # 2. 创建或更新 GitHub Release
  $prevEap = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  & gh release view $tag --repo $Repo 1>$null 2>$null
  $releaseExists = ($LASTEXITCODE -eq 0)
  $ErrorActionPreference = $prevEap

  if (-not $releaseExists) {
    Write-Host "[发布] 正在创建 GitHub Release $tag 并上传资产..."
    $ghArgs = @(
      'release', 'create', $tag
    ) + $uploadFiles + @(
      '--repo', $Repo,
      '--title', "app-platform $tag",
      '--notes-file', $notesFile
    )
    if ($isPrerelease) {
      $ghArgs += '--prerelease'
    } elseif (-not $Draft) {
      $ghArgs += '--latest'
    }
    if ($Draft) {
      $ghArgs += '--draft'
    }
    & gh @ghArgs
    if ($LASTEXITCODE -ne 0) { throw "创建 GitHub Release $tag 失败 (exit=$LASTEXITCODE)" }
  } else {
    Write-Host "[发布] GitHub Release $tag 已存在，更新说明并覆盖上传资产..."
    & gh release edit $tag --repo $Repo --title "app-platform $tag" --notes-file $notesFile
    if ($LASTEXITCODE -ne 0) { throw "更新 GitHub Release 说明失败 (exit=$LASTEXITCODE)" }
    $uploadArgs = @('release', 'upload', $tag) + $uploadFiles + @('--repo', $Repo, '--clobber')
    & gh @uploadArgs
    if ($LASTEXITCODE -ne 0) { throw "覆盖上传 GitHub Release 资产失败 (exit=$LASTEXITCODE)" }
  }

  Write-Host ''
  Write-Host "[发布成功] 正在复核远端 Release 资产清单..."
  & gh release view $tag --repo $Repo --json url,tagName,isDraft,isPrerelease,assets --jq '{url: .url, tag: .tagName, draft: .isDraft, prerelease: .isPrerelease, assets: [.assets[] | {name: .name, size: .size}]}'
} finally {
  if ($null -eq $prevGhToken) {
    Remove-Item Env:\GH_TOKEN -ErrorAction SilentlyContinue
  } else {
    $env:GH_TOKEN = $prevGhToken
  }
  Pop-Location
}

[CmdletBinding()]
param(
  [string]$ExePath = '',
  [string]$OutPrefix = 'ap-verify',
  [switch]$SeedSamples,
  [string]$SingleView = '',
  [string]$SelectedAppId = 'app_demo_bevy',
  [string]$Theme = 'light',
  [double]$Zoom = 1.0,
  [string]$SidebarSort = 'recent',
  [switch]$OpenSettings,
  [string]$SettingsSection = '',
  [int]$WaitSeconds = 5
)

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($ExePath)) {
  $repoRoot = Split-Path -Parent $PSScriptRoot
  $ExePath = Join-Path $repoRoot 'target\release\app-platform.exe'
}
if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
  throw "未找到待验收的可执行文件：$ExePath"
}

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ApWinVerify {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc fn, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder sb, int maxCount);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    public static void EnablePerMonitorDpiV2() {
        try {
            if (!SetProcessDpiAwarenessContext(new IntPtr(-4))) {
                SetProcessDPIAware();
            }
        } catch {
            try { SetProcessDPIAware(); } catch {}
        }
    }

    public static IntPtr FindMainWindow(uint pid) {
        IntPtr best = IntPtr.Zero;
        int bestArea = 0;
        EnumWindows((hWnd, _) => {
            uint wp; GetWindowThreadProcessId(hWnd, out wp);
            if (wp != pid || !IsWindowVisible(hWnd)) return true;
            var cls = new System.Text.StringBuilder(64);
            GetClassName(hWnd, cls, cls.Capacity);
            if (cls.ToString() == "ConsoleWindowClass") return true;
            RECT r;
            if (GetWindowRect(hWnd, out r)) {
                int w = r.Right - r.Left, h = r.Bottom - r.Top;
                if (w >= 600 && h >= 400 && w * h > bestArea) {
                    bestArea = w * h;
                    best = hWnd;
                }
            }
            return true;
        }, IntPtr.Zero);
        return best;
    }
}
"@

[ApWinVerify]::EnablePerMonitorDpiV2()
Add-Type -AssemblyName System.Drawing

function Invoke-SinglePerspective(
  [string]$Tag,
  [string]$Theme,
  [double]$Zoom,
  [bool]$Maximized,
  [string]$ActiveView,
  [bool]$WithSettings = $false,
  [string]$Section = ''
) {
  $stateDir = Join-Path $env:TEMP "$OutPrefix-state-$Tag-$(Get-Random)"
  New-Item -ItemType Directory -Force -Path $stateDir | Out-Null

  $selApp = if ([string]::IsNullOrWhiteSpace($SelectedAppId)) { $null } else { $SelectedAppId }
  $prefs = [ordered]@{
    theme = $Theme
    uiZoom = $Zoom
    sidebarWidth = 296
    sidebarCollapsed = $false
    windowWidth = 1320
    windowHeight = 840
    maximized = $Maximized
    activeView = $ActiveView
    selectedAppId = $selApp
    sidebarFilter = 'all'
    sidebarSort = $SidebarSort
    exitProcessPolicy = 'keep_external_stop_managed'
    minimizeToTray = $false
    mcpKeepaliveLimit = 5
    mcpDataDirMode = 'share_native'
    pollIntervalMs = 1500
  }
  $utf8 = [System.Text.UTF8Encoding]::new($false)
  [System.IO.File]::WriteAllText(
    (Join-Path $stateDir 'preferences.json'),
    ($prefs | ConvertTo-Json -Depth 5),
    $utf8
  )

  if ($SeedSamples) {
    $apps = @()
    $bevyRoot = @('D:\Workspace\GithubSelf\bevy', 'F:\okzkx\bevy') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'target\release\ash_renderer.exe') } | Select-Object -First 1
    if ($bevyRoot) {
      $bevyExe = Join-Path $bevyRoot 'target\release\ash_renderer.exe'
      $apps += [ordered]@{
        id = 'app_demo_bevy'
        name = 'bevy (ash_renderer)'
        originalName = 'bevy (ash_renderer)'
        kind = 'source_exe'
        rootPath = $bevyRoot
        entryPath = $bevyExe
        candidateExes = @($bevyExe)
        profiles = @(
          [ordered]@{
            id = 'default'
            name = 'Release 默认'
            exePath = $bevyExe
            args = @()
            workingDir = $bevyRoot
            env = @{}
            hideConsole = $false
          }
        )
        activeProfileId = 'default'
        peMeta = @{}
        group = '源码工程'
        tags = @('Bevy', 'Vulkan')
        note = 'Rust 源码渲染器主样例'
        pinned = $true
        addedAt = 1766500000
        lastOpenedAt = ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 120)
      }
    }
    if (Test-Path -LiteralPath 'C:\Program Files\Everything\Everything.exe') {
      $apps += [ordered]@{
        id = 'app_demo_everything'
        name = 'Everything'
        originalName = 'Everything'
        kind = 'desktop_exe'
        rootPath = 'C:\Program Files\Everything'
        entryPath = 'C:\Program Files\Everything\Everything.exe'
        candidateExes = @('C:\Program Files\Everything\Everything.exe')
        profiles = @(
          [ordered]@{
            id = 'default'
            name = '默认启动'
            exePath = 'C:\Program Files\Everything\Everything.exe'
            args = @()
            workingDir = 'C:\Program Files\Everything'
            env = @{}
            hideConsole = $false
          }
        )
        activeProfileId = 'default'
        peMeta = @{}
        group = '桌面工具'
        tags = @('文件秒搜')
        note = '普通无源码安装目录样板'
        pinned = $false
        addedAt = 1766500010
      }
    }
    $scenesRoot = @('D:\Workspace\GithubSelf\agy-scenes', 'F:\okzkx\agy-scenes') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($scenesRoot) {
      $apps += [ordered]@{
        id = 'app_demo_scenes'
        name = 'agy-scenes'
        originalName = 'agy-scenes'
        kind = 'tauri_mcp'
        rootPath = $scenesRoot
        entryPath = $scenesRoot
        candidateExes = @()
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $scenesRoot 'mcp_config.json')
          serverName = 'agy-scenes'
          pluginRoot = $scenesRoot
          pluginId = 'agy-scenes'
          command = 'node'
          args = @('${PLUGIN_ROOT}/scripts/launch-mcp.mjs', '--data_dir=${PLUGIN_DATA}')
        }
        peMeta = @{}
        group = '源码工程'
        tags = @('Tauri', 'MCP')
        note = '尚未构建 Release 的 Tauri+MCP 双宿源码样板'
        pinned = $false
        addedAt = 1766500014
      }
    }
    $winAtlasRoot = @('D:\Workspace\GithubSelf\win-software-mgr', 'F:\okzkx\win-software-mgr') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($winAtlasRoot) {
      $winAtlasExe = Join-Path $winAtlasRoot 'target\release\win-software-mgr.exe'
      $apps += [ordered]@{
        id = 'app_demo_winatlas'
        name = 'WinAtlas · 视界清册'
        originalName = 'WinAtlas · 视界清册'
        kind = 'tauri_mcp'
        rootPath = $winAtlasRoot
        entryPath = $winAtlasRoot
        candidateExes = @(if (Test-Path -LiteralPath $winAtlasExe) { $winAtlasExe })
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $winAtlasRoot 'mcp_config.json')
          serverName = 'winatlas'
          pluginRoot = $winAtlasRoot
          pluginId = 'win-software-mgr'
          command = './target/release/win-software-mgr-mcp.exe'
          args = @('--mcp', '--plugin-root=${PLUGIN_ROOT}', '--data_dir=${PLUGIN_DATA}')
          standaloneExe = $(if (Test-Path -LiteralPath $winAtlasExe) { $winAtlasExe } else { $null })
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('Tauri', 'MCP')
        note = '缺 MCP Release 二进制的双宿 Tauri 样板'
        pinned = $false
        addedAt = 1766500016
      }
    }
    $artRoot = @('D:\Workspace\GithubSelf\agy-art-studio', 'F:\okzkx\agy-art-studio') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($artRoot) {
      $apps += [ordered]@{
        id = 'app_demo_art'
        name = 'agy-art-studio'
        originalName = 'agy-art-studio'
        kind = 'tauri_mcp'
        rootPath = $artRoot
        entryPath = $artRoot
        candidateExes = @()
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $artRoot 'mcp_config.json')
          serverName = 'agy-art-studio'
          pluginRoot = $artRoot
          pluginId = 'agy-art-studio'
          command = 'node'
          args = @('${PLUGIN_ROOT}/server/index.mjs', '--data_dir=${PLUGIN_DATA}')
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'Art')
        note = '全链路多工坊美术验收台（含 README 与预览图）'
        pinned = $false
        addedAt = 1766500018
      }
    }
    $pmRoot = @('D:\Workspace\GithubSelf\projects-mgr', 'F:\okzkx\projects-mgr') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($pmRoot) {
      $pmExe = Join-Path $pmRoot 'target\release\projects-mgr.exe'
      $apps += [ordered]@{
        id = 'app_demo_pm'
        name = 'Projects Mgr'
        originalName = 'Projects Mgr'
        kind = 'tauri_mcp'
        rootPath = $pmRoot
        entryPath = $pmRoot
        candidateExes = @(if (Test-Path -LiteralPath $pmExe) { $pmExe })
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $pmRoot 'mcp_config.json')
          serverName = 'projects-mgr'
          pluginRoot = $pmRoot
          pluginId = 'projects-mgr'
          command = './target/release/projects-mgr-mcp.exe'
          args = @('--mcp', '--plugin-root=${PLUGIN_ROOT}', '--data_dir=${PLUGIN_DATA}')
          standaloneExe = $(if (Test-Path -LiteralPath $pmExe) { $pmExe } else { $null })
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'Tauri')
        note = '已接入 SEP-1865 MCP 右侧直显样板'
        pinned = $true
        addedAt = 1766500020
        lastOpenedAt = ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 15)
      }
    }
    $gpRoot = @('D:\Workspace\GithubSelf\game-platform', 'F:\okzkx\game-platform') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($gpRoot) {
      $gpExe = Join-Path $gpRoot 'target\release\game-platform.exe'
      $apps += [ordered]@{
        id = 'app_demo_gp'
        name = 'game-platform'
        originalName = 'game-platform'
        kind = 'tauri_mcp'
        rootPath = $gpRoot
        entryPath = $gpRoot
        candidateExes = @(if (Test-Path -LiteralPath $gpExe) { $gpExe })
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $gpRoot 'mcp_config.json')
          serverName = 'game-platform'
          pluginRoot = $gpRoot
          pluginId = 'game-platform'
          command = './target/release/game-platform-mcp.exe'
          args = @('--plugin-root=${PLUGIN_ROOT}', '--data-dir=${PLUGIN_DATA}')
          standaloneExe = $(if (Test-Path -LiteralPath $gpExe) { $gpExe } else { $null })
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'Three.js')
        note = '桌面端 Three.js 3D 小游戏聚合平台'
        pinned = $false
        addedAt = 1766500022
      }
    }
    $rcRoot = @('D:\Workspace\GithubSelf\render-cat', 'F:\okzkx\render-cat') | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'mcp_config.json') } | Select-Object -First 1
    if ($rcRoot) {
      $rcExe = Join-Path $rcRoot 'target\release\render-cat.exe'
      $apps += [ordered]@{
        id = 'app_demo_rc'
        name = 'render-cat'
        originalName = 'render-cat'
        kind = 'tauri_mcp'
        rootPath = $rcRoot
        entryPath = $rcRoot
        candidateExes = @(if (Test-Path -LiteralPath $rcExe) { $rcExe })
        profiles = @()
        mcp = [ordered]@{
          configPath = (Join-Path $rcRoot 'mcp_config.json')
          serverName = 'render-cat'
          pluginRoot = $rcRoot
          pluginId = 'render-cat'
          command = './target/release/render-cat-mcp.exe'
          args = @('--mcp', '--plugin-root=${PLUGIN_ROOT}', '--data_dir=${PLUGIN_DATA}')
          standaloneExe = $(if (Test-Path -LiteralPath $rcExe) { $rcExe } else { $null })
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'GPU')
        note = 'GPU 截帧分析与 AI 渲染调试工作台'
        pinned = $false
        addedAt = 1766500024
      }
    }
    if (Test-Path -LiteralPath 'F:\Pook\dsh_dashboard\mcp_config.json') {
      $apps += [ordered]@{
        id = 'app_demo_dsh'
        name = 'dsh-dashboard'
        originalName = 'dsh-dashboard'
        kind = 'tauri_mcp'
        rootPath = 'F:\Pook\dsh_dashboard'
        entryPath = 'F:\Pook\dsh_dashboard'
        candidateExes = @()
        profiles = @()
        mcp = [ordered]@{
          configPath = 'F:\Pook\dsh_dashboard\mcp_config.json'
          serverName = 'dsh-dashboard'
          pluginRoot = 'F:\Pook\dsh_dashboard'
          pluginId = 'dsh-dashboard'
          command = './target/release/dsh-dashboard-cli.exe'
          args = @('--mcp', '--plugin-root=${PLUGIN_ROOT}', '--data-dir=${PLUGIN_DATA}')
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'Tauri')
        note = '大世界仪表盘右侧直显样板'
        pinned = $false
        addedAt = 1766500025
      }
    }
    if (Test-Path -LiteralPath 'F:\okzkx\agent-mgr\mcp_config.json') {
      $apps += [ordered]@{
        id = 'app_demo_am'
        name = 'Agent Mgr'
        originalName = 'Agent Mgr'
        kind = 'tauri_mcp'
        rootPath = 'F:\okzkx\agent-mgr'
        entryPath = 'F:\okzkx\agent-mgr'
        candidateExes = @()
        profiles = @()
        mcp = [ordered]@{
          configPath = 'F:\okzkx\agent-mgr\mcp_config.json'
          serverName = 'agent-mgr'
          pluginRoot = 'F:\okzkx\agent-mgr'
          pluginId = 'agent-mgr'
          command = 'node'
          args = @('${PLUGIN_ROOT}/bin/launch-mcp.mjs', '--data_dir=${PLUGIN_DATA}')
        }
        peMeta = @{}
        group = '效率插件'
        tags = @('MCP', 'Skills')
        note = 'Node 引导式 SEP-1865 MCP 右侧直显样板'
        pinned = $false
        addedAt = 1766500030
      }
    }
    if (Test-Path -LiteralPath 'F:\okzkx\feishu-claude-app\src-tauri\tauri.conf.json') {
      $apps += [ordered]@{
        id = 'app_demo_feishu'
        name = 'feishu-claude-app'
        originalName = 'feishu-claude-app'
        kind = 'tauri_source'
        rootPath = 'F:\okzkx\feishu-claude-app'
        entryPath = 'F:\okzkx\feishu-claude-app'
        candidateExes = @()
        profiles = @()
        peMeta = @{}
        group = '源码工程'
        tags = @('Tauri')
        note = '未接 MCP 的自有源码 Tauri 样板'
        pinned = $false
        addedAt = 1766500040
      }
    }

    $reg = [ordered]@{
      schemaVersion = 1
      apps = $apps
      groups = @('默认分组', '源码工程', '桌面工具', '效率插件')
      workSets = @(
        [ordered]@{
          id = 'ws_demo_daily'
          name = '日常研发联调'
          description = '一键顺序拉起 Bevy 渲染器、Projects Mgr 内嵌与 Everything'
          appIds = @('app_demo_bevy', 'app_demo_pm', 'app_demo_everything')
          staggerMs = 450
        }
      )
    }
    [System.IO.File]::WriteAllText(
      (Join-Path $stateDir 'registry.json'),
      ($reg | ConvertTo-Json -Depth 8),
      $utf8
    )
  }

  $mcpWatchNames = @('projects-mgr-mcp', 'agent-mgr-mcp', 'dsh-dashboard-cli')
  $beforeMcpPids = @{}
  foreach ($n in $mcpWatchNames) {
    $beforeMcpPids[$n] = @(Get-Process -Name $n -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
  }

  $launchArgs = @('--state-dir', $stateDir)
  if ($WithSettings) {
    if (-not [string]::IsNullOrWhiteSpace($Section)) {
      $launchArgs += "--open-settings=$Section"
    } else {
      $launchArgs += '--open-settings'
    }
  }
  $proc = Start-Process -FilePath $ExePath -ArgumentList $launchArgs -PassThru
  try {
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80; $i++) {
      Start-Sleep -Milliseconds 250
      if ($proc.HasExited) {
        throw "[$Tag] 进程提前退出，ExitCode=$($proc.ExitCode)"
      }
      $cand = [ApWinVerify]::FindMainWindow([uint32]$proc.Id)
      if ($cand -ne [IntPtr]::Zero) {
        $hwnd = $cand
        break
      }
    }
    if ($hwnd -eq [IntPtr]::Zero) {
      throw "[$Tag] 未找到可见主窗口（>=600x400）"
    }

    # 等待 WebView2 首屏加载与内嵌 MCP 首屏渲染完成
    Start-Sleep -Seconds $WaitSeconds

    $rect = New-Object ApWinVerify+RECT
    [ApWinVerify]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $gfx.GetHdc()
    try {
      [ApWinVerify]::PrintWindow($hwnd, $hdc, 2) | Out-Null
    } finally {
      $gfx.ReleaseHdc($hdc)
      $gfx.Dispose()
    }
    $pngPath = Join-Path $env:TEMP "$OutPrefix-$Tag.png"
    $bmp.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()

    # 发送标准 WM_CLOSE 验证点 X 能在 3 秒内干净退出
    [ApWinVerify]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    if (-not $proc.WaitForExit(3000)) {
      Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
      throw "[$Tag] 发送 WM_CLOSE 后 3 秒内未退出，请检查 capabilities 权限或关窗拦截！"
    }
    if ($proc.ExitCode -ne 0) {
      throw "[$Tag] 进程退出码非零：ExitCode=$($proc.ExitCode)"
    }

    # 验证退出后无新增残留 MCP 子进程
    Start-Sleep -Milliseconds 600
    foreach ($n in $mcpWatchNames) {
      $afterPids = @(Get-Process -Name $n -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
      $leaked = @($afterPids | Where-Object { $beforeMcpPids[$n] -notcontains $_ })
      if ($leaked.Count -gt 0) {
        throw "[$Tag] 退出后发现残留 MCP 子进程 $n PID=$($leaked -join ',')"
      }
    }

    Write-Host "[OK] $Tag => $pngPath (${w}x${h}, ExitCode=$($proc.ExitCode), 0 leaked MCP procs)"
  } finally {
    if (-not $proc.HasExited) {
      Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $stateDir -Recurse -Force -ErrorAction SilentlyContinue
  }
}

if (-not [string]::IsNullOrWhiteSpace($SingleView)) {
  $suffix = if ($OpenSettings) {
    if (-not [string]::IsNullOrWhiteSpace($SettingsSection)) { "-settings-$SettingsSection" } else { '-settings' }
  } else { '' }
  $zoomTag = if ([math]::Abs($Zoom - 1.0) -gt 0.01) { "-" + [int][math]::Round($Zoom * 100) } else { "" }
  Invoke-SinglePerspective -Tag "$SingleView-$Theme$zoomTag$suffix" -Theme $Theme -Zoom $Zoom -Maximized $false -ActiveView $SingleView -WithSettings ([bool]$OpenSettings) -Section $SettingsSection
} else {
  Invoke-SinglePerspective -Tag 'warm-100' -Theme 'light' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $false
  Invoke-SinglePerspective -Tag 'warm-130-max' -Theme 'light' -Zoom 1.3 -Maximized $true -ActiveView 'workbench' -WithSettings $false
  Invoke-SinglePerspective -Tag 'dark-100' -Theme 'dark' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $false
  Invoke-SinglePerspective -Tag 'clean-white-100' -Theme 'clean_white' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $false
  if ($OpenSettings) {
    $sec = if (-not [string]::IsNullOrWhiteSpace($SettingsSection)) { $SettingsSection } else { '' }
    $secTag = if (-not [string]::IsNullOrWhiteSpace($sec)) { "-$sec" } else { '' }
    Invoke-SinglePerspective -Tag "settings$secTag-warm-100" -Theme 'light' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $true -Section $sec
    Invoke-SinglePerspective -Tag "settings$secTag-dark-100" -Theme 'dark' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $true -Section $sec
    Invoke-SinglePerspective -Tag "settings$secTag-clean-white-100" -Theme 'clean_white' -Zoom 1.0 -Maximized $false -ActiveView 'workbench' -WithSettings $true -Section $sec
    Invoke-SinglePerspective -Tag "settings$secTag-warm-130" -Theme 'light' -Zoom 1.3 -Maximized $false -ActiveView 'workbench' -WithSettings $true -Section $sec
  }
}

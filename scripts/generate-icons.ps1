# 生成 app-platform 暖纸墨蓝风格应用图标（32x32, 128x128, 256x256 PNG 与多尺寸 icon.ico）
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$iconsDir = Join-Path (Split-Path -Parent $PSScriptRoot) 'src-tauri\icons'
New-Item -ItemType Directory -Force -Path $iconsDir | Out-Null

function New-AppIconBitmap([int]$Size) {
  $bmp = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.Clear([System.Drawing.Color]::Transparent)

  $pad = [float]($Size * 0.06)
  $rectW = [float]($Size - 2 * $pad)
  $rad = [float]($Size * 0.22)

  # 圆角矩形路径
  $path = New-Object System.Drawing.Drawing2D.GraphicsPath
  $d = $rad * 2
  $path.AddArc($pad, $pad, $d, $d, 180, 90)
  $path.AddArc($pad + $rectW - $d, $pad, $d, $d, 270, 90)
  $path.AddArc($pad + $rectW - $d, $pad + $rectW - $d, $d, $d, 0, 90)
  $path.AddArc($pad, $pad + $rectW - $d, $d, $d, 90, 90)
  $path.CloseFigure()

  # 深墨蓝渐层底板
  $bgBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    (New-Object System.Drawing.PointF($pad, $pad)),
    (New-Object System.Drawing.PointF($Size, $Size)),
    ([System.Drawing.Color]::FromArgb(255, 27, 86, 142)),
    ([System.Drawing.Color]::FromArgb(255, 19, 59, 98))
  )
  $g.FillPath($bgBrush, $path)

  # 暖亚麻细描边
  $borderPen = New-Object System.Drawing.Pen(([System.Drawing.Color]::FromArgb(220, 248, 244, 216)), [Math]::Max(1.0, $Size * 0.03))
  $g.DrawPath($borderPen, $path)

  # 四格聚合浮卡意象（左上翠绿运行卡 + 其余象牙白暖纸卡）
  $ivoryBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(250, 252, 252, 243))
  $warmBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 248, 244, 216))
  $greenBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 52, 211, 153))

  $inner = $Size * 0.23
  $gap = $Size * 0.08
  $cell = ($Size - 2 * $inner - $gap) / 2.0
  $cr = [Math]::Max(2.0, $Size * 0.06)

  function Fill-RoundRect($gx, $brush, [float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $dd = $r * 2
    $p.AddArc($x, $y, $dd, $dd, 180, 90)
    $p.AddArc($x + $w - $dd, $y, $dd, $dd, 270, 90)
    $p.AddArc($x + $w - $dd, $y + $h - $dd, $dd, $dd, 0, 90)
    $p.AddArc($x, $y + $h - $dd, $dd, $dd, 90, 90)
    $p.CloseFigure()
    $gx.FillPath($brush, $p)
    $p.Dispose()
  }

  Fill-RoundRect $g $greenBrush $inner $inner $cell $cell $cr
  Fill-RoundRect $g $ivoryBrush ($inner + $cell + $gap) $inner $cell $cell $cr
  Fill-RoundRect $g $warmBrush $inner ($inner + $cell + $gap) $cell $cell $cr
  Fill-RoundRect $g $ivoryBrush ($inner + $cell + $gap) ($inner + $cell + $gap) $cell $cell $cr

  $greenBrush.Dispose(); $warmBrush.Dispose(); $ivoryBrush.Dispose()
  $borderPen.Dispose(); $bgBrush.Dispose(); $path.Dispose(); $g.Dispose()
  return $bmp
}

$sizes = @(
  @{ Name = '32x32.png'; Size = 32 },
  @{ Name = '128x128.png'; Size = 128 },
  @{ Name = '128x128@2x.png'; Size = 256 }
)

$pngBytesList = @()
foreach ($item in $sizes) {
  $bmp = New-AppIconBitmap -Size $item.Size
  $outPath = Join-Path $iconsDir $item.Name
  $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $pngBytesList += @{ Size = $item.Size; Bytes = $ms.ToArray() }
  $ms.Dispose()
  $bmp.Dispose()
}

# 打包多尺寸 PNG-in-ICO（Windows Vista+ 标准格式，Tauri/RC 原生支持）
$icoPath = Join-Path $iconsDir 'icon.ico'
$fs = [System.IO.File]::Create($icoPath)
$bw = New-Object System.IO.BinaryWriter($fs)
try {
  $count = $pngBytesList.Count
  $bw.Write([uint16]0) # Reserved
  $bw.Write([uint16]1) # Type = ICO
  $bw.Write([uint16]$count)
  $offset = 6 + 16 * $count
  foreach ($entry in $pngBytesList) {
    $dim = if ($entry.Size -ge 256) { [byte]0 } else { [byte]$entry.Size }
    $bw.Write($dim)
    $bw.Write($dim)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$entry.Bytes.Length)
    $bw.Write([uint32]$offset)
    $offset += $entry.Bytes.Length
  }
  foreach ($entry in $pngBytesList) {
    $bw.Write($entry.Bytes)
  }
} finally {
  $bw.Dispose()
  $fs.Dispose()
}

Write-Host "已生成应用图标：$iconsDir"

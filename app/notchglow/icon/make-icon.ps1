# SPDX-License-Identifier: LicenseRef-NotchGlow
# notchglow.svg (Figma "Logo / Simge / D Ates bocegi", 32 px dis aktarim) -> notchglow.ico.
# Yalnizca duz path ve bir yuvarlak koseli rect okunur. Cizim degisince elle calistirilir.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, WindowsBase
$dir = $PSScriptRoot
[xml]$svg = Get-Content -Raw (Join-Path $dir 'notchglow.svg')
$bc = New-Object Windows.Media.BrushConverter
function Get-Brush($value) { if ($value) { $bc.ConvertFromString($value) } else { $null } }
$sizes = 16, 20, 24, 32, 48, 64, 256
$images = foreach ($s in $sizes) {
  $v = New-Object Windows.Media.DrawingVisual
  $c = $v.RenderOpen()
  $c.PushTransform((New-Object Windows.Media.ScaleTransform(($s / 32.0), ($s / 32.0))))
  foreach ($e in $svg.svg.ChildNodes) {
    if ($e.LocalName -eq 'rect') {
      $c.DrawRoundedRectangle((Get-Brush $e.fill), $null, (New-Object Windows.Rect(0, 0, 32, 32)), [double]$e.rx, [double]$e.rx)
    } elseif ($e.LocalName -eq 'path') {
      $pen = $null
      if ($e.stroke) {
        $pen = New-Object Windows.Media.Pen((Get-Brush $e.stroke), [double]::Parse($e.'stroke-width', [Globalization.CultureInfo]::InvariantCulture))
        if ($e.'stroke-linecap' -eq 'round') { $pen.StartLineCap = 'Round'; $pen.EndLineCap = 'Round' }
      }
      $c.DrawGeometry((Get-Brush $e.fill), $pen, [Windows.Media.Geometry]::Parse($e.d))
    }
  }
  $c.Pop(); $c.Close()
  $bmp = New-Object Windows.Media.Imaging.RenderTargetBitmap($s, $s, 96, 96, ([Windows.Media.PixelFormats]::Pbgra32))
  $bmp.Render($v)
  $enc = New-Object Windows.Media.Imaging.PngBitmapEncoder
  $enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
  $ms = New-Object IO.MemoryStream
  $enc.Save($ms)
  , $ms.ToArray()
}
$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
  $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
  $w.Write([uint16]1); $w.Write([uint16]32)
  $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
  $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write([byte[]]$img) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $dir 'notchglow.ico'), $out.ToArray())
"yazildi: notchglow.ico ($($out.Length) bayt, $($sizes -join ', ') px)"

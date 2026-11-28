# Notch durumları karşılaştırma sayfası (N-02, V-01, V-02; ADR 0005). Üst satır Figma
# referansları; altındaki satırlar her tema için uygulamanın kapalı / hover / kısa / açık
# yakalamaları (tools/gorsel/karsilastir.ps1 -Durum ...).
#
# Kullanım:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools/gorsel/durumlar.ps1 `
#     -Dir docs/gorsel/faz1/durumlar -Figma docs/gorsel/faz1/figma -Shape yuzen-ada `
#     -Out docs/gorsel/faz1/durumlar-yuzen-ada-koyu.png
param(
  [Parameter(Mandatory)][string]$Dir,
  [Parameter(Mandatory)][string]$Figma,
  [Parameter(Mandatory)][string]$Out,
  [ValidateSet("notch", "yuzen-ada")][string]$Shape = "yuzen-ada",
  [double]$Scale = 0.5
)
Add-Type -AssemblyName System.Drawing
$themes = @("liquid-glass", "material-you", "buzlu-cam", "duz", "yuksek-kontrast")
$states = @("kapali", "hover", "kisa", "acik")
# Figma referansları (Liquid Glass, Yüzen Ada, Koyu): içerikli bileşenler; yalnızca şekil,
# yüzey, kenar ve gölge karşılaştırılır. İçerik sonraki adımlarda gelir.
$refs = @(
  (Join-Path $Figma "figma-liquid-glass-$Shape-koyu-kapali.png"),
  (Join-Path $Figma "figma-hover-onizleme.png"),
  (Join-Path $Figma "figma-kisa-wifi.png"),
  (Join-Path $Figma "figma-acik-medya-yok.png")
)
$sample = [System.Drawing.Image]::FromFile((Join-Path $Dir "kabuk-liquid-glass-$Shape-koyu-kapali.png"))
$cw = [int]($sample.Width * $Scale); $ch = [int]($sample.Height * $Scale); $sample.Dispose()
$label = 130; $head = 24
$W = $label + $states.Count * $cw
$H = $head + ($themes.Count + 1) * $ch
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode = 'HighQualityBicubic'
$g.Clear([System.Drawing.Color]::FromArgb(24, 24, 27))
$font = New-Object System.Drawing.Font("Segoe UI", 9)
$fg = [System.Drawing.Brushes]::Gainsboro
for ($c = 0; $c -lt $states.Count; $c++) { $g.DrawString($states[$c], $font, $fg, $label + $c * $cw + 6, 4) }

function Put([string]$path, [int]$x, [int]$y, [bool]$fit) {
  if (-not (Test-Path $path)) { return }
  $img = [System.Drawing.Image]::FromFile((Resolve-Path $path).Path)
  if ($fit) {
    $k = [Math]::Min($cw / $img.Width, $ch / $img.Height)
    $w = [int]($img.Width * $k); $h = [int]($img.Height * $k)
    $g.DrawImage($img, $x + [int](($cw - $w) / 2), $y, $w, $h)
  } else {
    $g.DrawImage($img, $x, $y, $cw, $ch)
  }
  $img.Dispose()
}

$g.DrawString("Figma (LG)", $font, $fg, 6, $head + 6)
for ($c = 0; $c -lt $states.Count; $c++) { Put $refs[$c] ($label + $c * $cw) $head $true }
for ($r = 0; $r -lt $themes.Count; $r++) {
  $y = $head + ($r + 1) * $ch
  $g.DrawString($themes[$r], $font, $fg, 6, $y + 6)
  for ($c = 0; $c -lt $states.Count; $c++) {
    Put (Join-Path $Dir "kabuk-$($themes[$r])-$Shape-koyu-$($states[$c]).png") ($label + $c * $cw) $y $false
  }
}
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
$Out

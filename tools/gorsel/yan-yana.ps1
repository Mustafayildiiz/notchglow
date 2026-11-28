# Figma ↔ uygulama yan yana karşılaştırma sayfası (ADR 0005). Her satır: Figma karesi
# (uygulamanın ölçeğine büyütülmüş) | uygulama yakalaması.
#
# Kullanım:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools/gorsel/yan-yana.ps1 `
#     -Dir docs/gorsel/faz1 -Out docs/gorsel/faz1/karsilastirma-koyu-kapali.png -Sonek koyu-kapali
param(
  [Parameter(Mandatory)][string]$Dir,
  [Parameter(Mandatory)][string]$Out,
  [string]$Sonek = "koyu-kapali"
)
Add-Type -AssemblyName System.Drawing
$themes = @("liquid-glass", "material-you", "buzlu-cam", "duz", "yuksek-kontrast")
$shapes = @("notch", "yuzen-ada")
$pairs = @()
foreach ($t in $themes) { foreach ($s in $shapes) {
  $pairs += , @("$t-$s", (Join-Path $Dir "figma/figma-$t-$s-$Sonek.png"), (Join-Path $Dir "kabuk-$t-$s-$Sonek.png"))
} }
$first = [System.Drawing.Image]::FromFile($pairs[0][2])
$w = $first.Width; $h = $first.Height; $first.Dispose()
$label = 18
$sheet = New-Object System.Drawing.Bitmap ($w * 2 + 12), (($h + $label) * $pairs.Count)
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.Clear([System.Drawing.Color]::FromArgb(20, 20, 22))
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$font = New-Object System.Drawing.Font "Segoe UI", 9
for ($i = 0; $i -lt $pairs.Count; $i++) {
  $y = $i * ($h + $label)
  $g.DrawString("$($pairs[$i][0])   (sol: Figma | sag: NotchGlow)", $font, [System.Drawing.Brushes]::White, 4, $y + 1)
  $fig = [System.Drawing.Image]::FromFile($pairs[$i][1])
  $app = [System.Drawing.Image]::FromFile($pairs[$i][2])
  $g.DrawImage($fig, 0, $y + $label, $w, $h)
  $g.DrawImage($app, $w + 12, $y + $label, $w, $h)
  $fig.Dispose(); $app.Dispose()
}
$sheet.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
"ok $Out"

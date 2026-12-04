# Faz 1 görsel karşılaştırma (V-01, V-02; ADR 0005): her tema × şekil için notch'u nötr
# arka plan önünde başlatır ve yalnızca arka plan penceresinin kapladığı bölgeyi yakalar.
# Kişisel ekran içeriği görüntüye girmez.
#
# Exe geliştirici seçenekleriyle derlenmelidir (--config, --state):
#   cargo build --release -p notchglow --features dev
#
# Kullanım:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools/gorsel/karsilastir.ps1 `
#     -Exe target/release/notchglow.exe -OutDir docs/gorsel/faz1 [-Tone 0]
#     [-Durum kapali|hover|kisa|acik] [-W 375 -H 120 -Zemin docs/gorsel/faz1/figma/zemin-duvar-kagidi.png]
#     [-Medya]  # --fake-media: Figma'daki örnek medya (kişisel müzik görüntüye girmez)
#     [-Sozler synced|plain|loading|notfound|instrumental|error -H 400]  # açık söz görünümü,
#        sahte medya + sahte sözler (LRCLIB'e istek gitmez; M-06)
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$OutDir,
  [int]$Tone = 0,
  [ValidateSet("kapali", "hover", "kisa", "acik")][string]$Durum = "kapali",
  [int]$W = 640,
  [int]$H = 300,
  # Zemin görseli (ör. docs/gorsel/faz1/figma/zemin-duvar-kagidi.png): W x H'ye gerilir.
  [string]$Zemin = "",
  [switch]$Medya,
  [string]$Sozler = ""
)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class NgGorsel { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); }
"@
[NgGorsel]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
New-Item -ItemType Directory -Force $OutDir | Out-Null

$themes = @("liquid-glass", "material-you", "buzlu-cam", "duz", "yuksek-kontrast")
$shapes = @("notch", "yuzen-ada")
$tones = @("koyu", "acik")
# ADR 0005: Koyu ton için koyu gri, Açık ton için açık gri zemin.
$ground = if ($Tone -eq 0) { [System.Drawing.Color]::FromArgb(46, 46, 50) } else { [System.Drawing.Color]::FromArgb(232, 232, 236) }

$scr = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$x = $scr.Left + [int](($scr.Width - $W) / 2)
$y = $scr.Top
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.ShowInTaskbar = $false
$form.TopMost = $true
$form.BackColor = $ground
if ($Zemin -ne "") {
  $form.BackgroundImage = [System.Drawing.Image]::FromFile((Resolve-Path $Zemin).Path)
  $form.BackgroundImageLayout = 'Stretch'
}
$form.Bounds = New-Object System.Drawing.Rectangle($x, $y, $W, $H)
$form.Show()

function Pump([int]$ms) {
  $end = [DateTime]::Now.AddMilliseconds($ms)
  while ([DateTime]::Now -lt $end) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 }
}

# Durum → --state; görünürlük "fixed" ve monitör "primary": arka plan penceresi notch alanını
# örtse de notch gizlenmez (Akıllı mod) ve ana monitörde kalır.
$state = @{ "kapali" = "closed"; "hover" = "hover"; "kisa" = "short"; "acik" = "open" }[$Durum]
$cfg = Join-Path $env:TEMP "notchglow-karsilastir.toml"

$results = @()
for ($t = 0; $t -lt $themes.Count; $t++) {
  for ($s = 0; $s -lt $shapes.Count; $s++) {
    @(
      "[notch]",
      "theme = `"$($themes[$t])`"",
      "tone = `"$($tones[$Tone])`"",
      "shape = `"$($shapes[$s])`"",
      "visibility = `"fixed`"",
      "monitor = `"primary`""
    ) | Set-Content -Encoding ascii $cfg
    $appArgs = @("--config", "`"$cfg`"", "--state", $state)
    if ($Medya -or $Sozler -ne "") { $appArgs += "--fake-media" }
    if ($Sozler -ne "") { $appArgs += @("--fake-lyrics", $Sozler, "--lyrics") }
    $p = Start-Process -FilePath $Exe -ArgumentList $appArgs -PassThru
    Pump 1800
    $prefix = if ($Sozler -ne "") { "soz-$Sozler" } elseif ($Medya) { "medya" } else { "kabuk" }
    $name = "$prefix-$($themes[$t])-$($shapes[$s])-$($tones[$Tone])-$Durum.png"
    $bmp = New-Object System.Drawing.Bitmap $W, $H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $OutDir $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    Stop-Process -Id $p.Id -Force
    $p.WaitForExit()
    Pump 300
    $results += $name
  }
}
$form.Close()
$results

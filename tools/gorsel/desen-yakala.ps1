# Desenli (şeritli) arka planla notch yakalama: cam bulanıklığını görmek için (ADR 0005/0006).
# Exe `--features dev` ile derlenmelidir (--debug-toggles).
param([string]$Exe, [string]$OutDir, [string]$Prefix = "cam", [int]$W = 760, [int]$H = 300, [string[]]$ExtraArgs = @())
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class NgDpi3 { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); }
"@
[NgDpi3]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
$scr = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$x = $scr.Left + [int](($scr.Width - $W) / 2)
$y = $scr.Top
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.ShowInTaskbar = $false
$form.TopMost = $true
$form.Bounds = New-Object System.Drawing.Rectangle($x, $y, $W, $H)
$colors = @([System.Drawing.Color]::FromArgb(230,51,0), [System.Drawing.Color]::FromArgb(0,153,230), [System.Drawing.Color]::FromArgb(51,204,51), [System.Drawing.Color]::FromArgb(240,240,240), [System.Drawing.Color]::FromArgb(34,34,34))
$form.Add_Paint({ param($s, $e)
  $i = 0
  for ($sx = 0; $sx -lt $W; $sx += 16) {
    $b = New-Object System.Drawing.SolidBrush $colors[$i % $colors.Count]
    $e.Graphics.FillRectangle($b, $sx, 0, 16, $H); $b.Dispose(); $i++
  }
})
$form.Show()
[System.Windows.Forms.Application]::DoEvents()
function Pump([int]$ms) { $end = [DateTime]::Now.AddMilliseconds($ms); while ([DateTime]::Now -lt $end) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
function Grab([string]$name) {
  $bmp = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $OutDir "$Prefix-$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
$p = Start-Process -FilePath $Exe -ArgumentList (@("--debug-toggles","1","--state","closed") + $ExtraArgs) -PassThru
Pump 1000
Grab "kapali"
Pump 330
Grab "ortasi"
Pump 1500
Grab "acik"
Stop-Process -Id $p.Id -Force
$form.Close()
"ok"

# Efekt penceresi doğrulaması (ADR 0010): gölge çiziliyor mu, tıklama başka sürece geçiyor mu?
# Nötr gri form (bu süreç) notch'un altında durur; yalnızca formun bölgesi yakalanır (ADR 0005).
param([string]$Exe, [string]$OutDir, [int]$W = 760, [int]$H = 300)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class NgIn {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
}
"@
[NgIn]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
$scr = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$scale = 1.25
$x = $scr.Left + [int](($scr.Width - $W) / 2)
$y = $scr.Top
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.ShowInTaskbar = $false
$form.TopMost = $true
$form.BackColor = [System.Drawing.Color]::FromArgb(46, 46, 50)
$form.Bounds = New-Object System.Drawing.Rectangle($x, $y, $W, $H)
$script:clicks = 0
$form.Add_MouseDown({ $script:clicks++ })
$form.Show()
[System.Windows.Forms.Application]::DoEvents()

function Pump([int]$ms) { $end = [DateTime]::Now.AddMilliseconds($ms); while ([DateTime]::Now -lt $end) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 15 } }
function Grab([string]$name) {
  $bmp = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $OutDir $name), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
function Click([int]$cx, [int]$cy) {
  [NgIn]::SetCursorPos($cx, $cy) | Out-Null
  [NgIn]::mouse_event(0x2, 0, 0, 0, [UIntPtr]::Zero); [NgIn]::mouse_event(0x4, 0, 0, 0, [UIntPtr]::Zero)
}

$old = New-Object NgIn+POINT; [NgIn]::GetCursorPos([ref]$old) | Out-Null
$p = Start-Process -FilePath $Exe -PassThru
Pump 1500
Grab "efekt-kapali.png"

$cx = $scr.Left + [int]($scr.Width / 2)
$pillBottom = $scr.Top + [int]((14 + 34) * $scale)
# 1) Gölge alanı: hapın 25 px altı (notch bölgesi dışı, efekt penceresi içi) → forma geçmeli.
Click $cx ($pillBottom + 25); Pump 400
$shadowClicks = $script:clicks
# 2) Hapın ortası: notch alır (açılır) → forma geçmemeli.
Click $cx ($scr.Top + [int]((14 + 17) * $scale)); Pump 1200
$pillClicks = $script:clicks - $shadowClicks
Grab "efekt-acik.png"

[NgIn]::SetCursorPos($old.X, $old.Y) | Out-Null
Stop-Process -Id $p.Id -Force
$form.Close()
"golge_alani_forma_gecen=$shadowClicks hap_tiklamasi_forma_gecen=$pillClicks"

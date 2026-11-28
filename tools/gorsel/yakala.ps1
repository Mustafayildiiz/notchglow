# Ekranın belirli bir dikdörtgenini PNG olarak kaydeder (ADR 0005: yalnızca nötr arka
# planın kapladığı bölge yakalanır). Kullanım: yakala.ps1 -X 0 -Y 0 -W 100 -H 100 -Out a.png
param([int]$X, [int]$Y, [int]$W, [int]$H, [string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class NgDpi { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); }
"@
[NgDpi]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)

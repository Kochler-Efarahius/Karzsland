
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class W2 {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  public struct RECT { public int L, T, R, B; }
}
'@
$p = Get-Process karzsland -ErrorAction Stop | Where-Object { $_.MainWindowTitle -ne '' } | Select-Object -First 1
$h = $p.MainWindowHandle
[W2]::SetWindowPos($h,[IntPtr](-1),100,60,1440,900,0x0040) | Out-Null
Start-Sleep -Milliseconds 1500
$r=New-Object W2+RECT
[W2]::GetWindowRect($h,[ref]$r)|Out-Null
$w=$r.R-$r.L; $ht=$r.B-$r.T
Write-Output ('RECT ' + $r.L + ' ' + $r.T + ' ' + $w + 'x' + $ht)
$bmp=New-Object System.Drawing.Bitmap($w,$ht)
$g=[System.Drawing.Graphics]::FromImage($bmp)
$dc=$g.GetHdc()
$ok=[W2]::PrintWindow($h,$dc,2)
$g.ReleaseHdc($dc)
Write-Output ('PRINT ' + $ok)
$bmp.Save('D:\桌面\卡兹陆\卡兹大陆\docs\07-验收\shots\55-sidebar-t93.png')
Write-Output 'SAVED'

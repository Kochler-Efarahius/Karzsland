
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class W5 {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  public struct RECT { public int L, T, R, B; }
}
'@
[W5]::SetProcessDPIAware() | Out-Null
$p = Get-Process karzsland -ErrorAction Stop | Where-Object { $_.MainWindowTitle -ne '' } | Select-Object -First 1
$h = $p.MainWindowHandle
[W5]::SetWindowPos($h,[IntPtr](-1),100,60,1440,900,0x0040) | Out-Null
Start-Sleep -Milliseconds 500
[W5]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 500
[System.Windows.Forms.SendKeys]::SendWait('{F8}')
Start-Sleep -Milliseconds 600
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Milliseconds 1500
$r=New-Object W5+RECT
[W5]::GetWindowRect($h,[ref]$r)|Out-Null
Write-Output ('RECT ' + $r.L + ' ' + $r.T + ' ' + $r.R + ' ' + $r.B)
$w=$r.R-$r.L; $ht=$r.B-$r.T
$bmp=New-Object System.Drawing.Bitmap($w,$ht)
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.L,$r.T,0,0,$bmp.Size)
$bmp.Save('D:\桌面\卡兹陆\卡兹大陆\docs\07-验收\shots\57-enter-jump-t93.png')
Write-Output 'SAVED'

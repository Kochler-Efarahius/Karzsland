
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class W6 {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  public struct RECT { public int L, T, R, B; }
}
'@
[W6]::SetProcessDPIAware() | Out-Null
$p = Get-Process karzsland -ErrorAction Stop | Where-Object { $_.MainWindowTitle -ne '' } | Select-Object -First 1
$h = $p.MainWindowHandle
[W6]::SetWindowPos($h,[IntPtr](-1),100,60,1440,900,0x0040) | Out-Null
Start-Sleep -Milliseconds 500
[W6]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 400
$r=New-Object W6+RECT
[W6]::GetWindowRect($h,[ref]$r)|Out-Null
if($r.L -ne 100 -or $r.T -ne 60 -or $r.R -ne 1540 -or $r.B -ne 960){ throw ('RECT MISMATCH ' + $r.L + ',' + $r.T + ',' + $r.R + ',' + $r.B) }
function Snap($path) {
  $b=New-Object System.Drawing.Bitmap(1440,900)
  $g=[System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen(100,60,0,0,$b.Size)
  $b.Save($path)
}
# 1) 滚动侧栏到底（悬停左栏 + 多次滚轮下滚）
[W6]::SetCursorPos(100+140, 60+500) | Out-Null
Start-Sleep -Milliseconds 300
for($i=0; $i -lt 18; $i++){ [W6]::mouse_event(0x0800,0,0,[uint32]4294967176,[IntPtr]::Zero); Start-Sleep -Milliseconds 60 }
Start-Sleep -Milliseconds 600
Snap('D:\桌面\卡兹陆\卡兹大陆\docs\07-验收\shots\58-sidebar-bottom-t93.png')
Write-Output 'SHOT58'
# 2) 点「列表」切视图（窗口内 ≈(103,152)）
[W6]::SetCursorPos(100+103, 60+152) | Out-Null
Start-Sleep -Milliseconds 200
[W6]::mouse_event(2,0,0,0,[IntPtr]::Zero); [W6]::mouse_event(4,0,0,0,[IntPtr]::Zero)
Start-Sleep -Milliseconds 1200
Snap('D:\桌面\卡兹陆\卡兹大陆\docs\07-验收\shots\59-list-view-t93.png')
Write-Output 'SHOT59'

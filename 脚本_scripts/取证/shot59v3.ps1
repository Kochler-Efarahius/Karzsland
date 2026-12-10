
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class W8 {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  public struct RECT { public int L, T, R, B; }
}
'@
[W8]::SetProcessDPIAware() | Out-Null
$p = Get-Process karzsland -ErrorAction Stop | Where-Object { $_.MainWindowTitle -ne '' } | Select-Object -First 1
$h = $p.MainWindowHandle
[W8]::SetWindowPos($h,[IntPtr](-1),100,60,1440,900,0x0040) | Out-Null
Start-Sleep -Milliseconds 400
[W8]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 300
$r=New-Object W8+RECT
[W8]::GetWindowRect($h,[ref]$r)|Out-Null
if($r.L -ne 100 -or $r.T -ne 60 -or $r.R -ne 1540 -or $r.B -ne 960){ throw ('RECT MISMATCH') }
function Click($wx, $wy) {
  [W8]::SetCursorPos(100+$wx, 60+$wy) | Out-Null
  Start-Sleep -Milliseconds 250
  [W8]::mouse_event(2,0,0,0,[IntPtr]::Zero); [W8]::mouse_event(4,0,0,0,[IntPtr]::Zero)
  Start-Sleep -Milliseconds 600
}
# 1) 清空全部（chips 行尾 窗口内 ≈(620,116)）
Click 620 116
# 2) 「列表」pill（视图行 窗口内 ≈(103,151)）
Click 103 151
Start-Sleep -Milliseconds 800
$b=New-Object System.Drawing.Bitmap(1440,900)
$g=[System.Drawing.Graphics]::FromImage($b)
$g.CopyFromScreen(100,60,0,0,$b.Size)
$b.Save('D:\桌面\卡兹陆\卡兹大陆\docs\07-验收\shots\59-list-view-t93.png')
Write-Output 'SHOT59-V3'

$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Runtime.InteropServices; using System.Text;
public struct R { public int L, T, Rr, B; }
public static class W {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref System.Drawing.Point p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int v);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, uint f, UIntPtr e);
  public static void Down() { mouse_event(2,0,0,0,UIntPtr.Zero); }
  public static void Up() { mouse_event(4,0,0,0,UIntPtr.Zero); }
}
'@
[void][W]::SetProcessDPIAware()
$zip = Get-ChildItem build -Filter '*-portable.zip' | Select-Object -First 1
Expand-Archive $zip.FullName C:\cap -Force
$exe = (Get-ChildItem C:\cap -Recurse -Filter brother-pdfly.exe | Select-Object -First 1).FullName
Add-Type -ReferencedAssemblies System.Windows.Forms @"
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Hook {
  delegate IntPtr P(int c, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, P p, IntPtr m, uint t);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll")] static extern IntPtr GetModuleHandle(string n);
  static P keep; public static System.Collections.Generic.List<string> Seen = new System.Collections.Generic.List<string>();
  public static void Start() { var t = new Thread(() => { keep = (c, w, l) => { if (c >= 0) { lock (Seen) { Seen.Add(Marshal.ReadInt32(l).ToString("X") + "/" + w.ToString() + "/" + Marshal.ReadInt32(l, 8).ToString("X")); } } return CallNextHookEx(IntPtr.Zero, c, w, l); }; SetWindowsHookEx(13, keep, GetModuleHandle(null), 0); System.Windows.Forms.Application.Run(); }); t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start(); }
}
"@
[Hook]::Start(); Start-Sleep 1; [W]::keybd_event(0x7B, 0, 0, [UIntPtr]::Zero); [W]::keybd_event(0x7B, 0, 2, [UIntPtr]::Zero); Start-Sleep 1
Write-Output "STATE the hook sees a test key: $([Hook]::Seen -join ' ')"; [Hook]::Seen.Clear()
$n = Start-Process notepad -PassThru; Start-Sleep 4
foreach ($k in 1..2) {
  $null = [W]::GetAsyncKeyState(0xA5); $null = [W]::GetAsyncKeyState(0xA4); $null = [W]::GetAsyncKeyState(0x12)
  $p = Start-Process $exe -PassThru
  for ($i = 0; $i -lt 120; $i++) { Start-Sleep -Milliseconds 500; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
  Start-Sleep 9
  Write-Output "STATE keys seen: [$([Hook]::Seen -join ' ')]"; [Hook]::Seen.Clear()
  Write-Output ("STATE start {0}: right Alt pressed {1}, left Alt {2}, any Alt {3}; in front {4}" -f $k, ([W]::GetAsyncKeyState(0xA5) -band 1), ([W]::GetAsyncKeyState(0xA4) -band 1), ([W]::GetAsyncKeyState(0x12) -band 1), ([W]::GetForegroundWindow() -eq $p.MainWindowHandle))
  Stop-Process -Id $p.Id; Start-Sleep 3
}

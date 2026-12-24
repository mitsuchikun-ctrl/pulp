# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
# What DevTools cannot reach: the desktop, native windows and menus, Explorer and the registry.
# screen.ps1 <action> <base64 of UTF-8 JSON>; prints one line of JSON. Keep this file ASCII.
param([string]$Action, [string]$Data = "e30=")
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$q = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Data)) | ConvertFrom-Json
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public class Info { public long hwnd; public uint pid; public string cls; public string title; }
  public static List<Info> List() {
    var all = new List<Info>();
    EnumWindows((h, p) => {
      if (!IsWindowVisible(h)) return true;
      var t = new StringBuilder(512); var c = new StringBuilder(256); uint pid;
      GetWindowText(h, t, 512); GetClassName(h, c, 256); GetWindowThreadProcessId(h, out pid);
      all.Add(new Info { hwnd = h.ToInt64(), pid = pid, cls = c.ToString(), title = t.ToString() });
      return true;
    }, IntPtr.Zero);
    return all;
  }
}
"@
[void][Win]::SetProcessDPIAware()
$AE = [Windows.Automation.AutomationElement]

function Out-Json($value) { ConvertTo-Json -InputObject $value -Depth 5 -Compress }
function Get-Descendants($hwnd) {
  $AE::FromHandle([IntPtr][long]$hwnd).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
}
function Open-Key($path) { [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($path) }
function Get-Value($path, $name) { $k = Open-Key $path; if ($k) { $k.GetValue($name) } }
function Get-Folders($folder) {
  foreach ($w in (New-Object -ComObject Shell.Application).Windows()) {
    try { if ($w.Document.Folder.Self.Path -eq $folder) { $w } } catch {}
  }
}

switch ($Action) {
  "shot" {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $bmp.Save($q.path, [Drawing.Imaging.ImageFormat]::Png)
    Out-Json @{ width = $b.Width; height = $b.Height }
  }
  "minimizeAll" { (New-Object -ComObject Shell.Application).MinimizeAll(); Out-Json $true }
  "windows" { Out-Json @([Win]::List()) }
  "processes" {
    Out-Json @(Get-CimInstance Win32_Process -Filter "Name='$($q.name)'" |
      ForEach-Object { @{ pid = $_.ProcessId; parent = $_.ParentProcessId; line = $_.CommandLine } })
  }
  "focus" {
    $h = [IntPtr][long]$q.hwnd
    # Whoever gave the last input may hand over the foreground: a mouse move of nothing. (A tap of
    # Alt does too, but it also opens the window's own menu mode.)
    [Win]::mouse_event(1, 0, 0, 0, [IntPtr]::Zero)
    [void][Win]::ShowWindow($h, 9); [void][Win]::SetForegroundWindow($h); Out-Json $true
  }
  "alt" { [Win]::keybd_event(0x12, 0, 0, [IntPtr]::Zero); [Win]::keybd_event(0x12, 0, 2, [IntPtr]::Zero); Out-Json $true }
  "close" { Out-Json ([Win]::PostMessage([IntPtr][long]$q.hwnd, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) }
  "keys" { [Windows.Forms.SendKeys]::SendWait($q.keys); Out-Json $true }
  "text" { Out-Json @(Get-Descendants $q.hwnd | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) }
  "registry" {
    $c = "Software\Classes"
    $verb = "$c\SystemFileAssociations\.pdf\shell\Pulp.Squeeze"
    $with = Open-Key "$c\.pdf\OpenWithProgids"
    Out-Json @{
      verb = [bool](Open-Key $verb)
      label = Get-Value $verb "MUIVerb"
      icon = Get-Value $verb "Icon"
      multi = Get-Value $verb "MultiSelectModel"
      command = Get-Value "$verb\command" ""
      progid = [bool](Open-Key "$c\Pulp.pdf")
      open = Get-Value "$c\Pulp.pdf\shell\open\command" ""
      openWith = [bool]($with -and ($with.GetValueNames() -contains "Pulp.pdf"))
      default = Get-Value "$c\.pdf" ""
    }
  }
  "setDefault" {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Classes\.pdf")
    if ($q.value) { $k.SetValue("", [string]$q.value) } else { $k.DeleteValue("", $false) }
    Out-Json $true
  }
  "browserArgs" {
    $k = [Microsoft.Win32.Registry]::LocalMachine.CreateSubKey("Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments")
    $k.SetValue("pulp.exe", [string]$q.args); Out-Json $true
  }
  "theme" {
    $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    $k.SetValue("AppsUseLightTheme", [int]$q.light, "DWord"); Out-Json $true
  }
  "explorer" {
    Out-Json @(Get-Folders $q.folder | ForEach-Object {
      @{ hwnd = [long]$_.HWND; selected = @($_.Document.SelectedItems() | ForEach-Object { $_.Path }) } })
  }
  "explorerClose" { Get-Folders $q.folder | ForEach-Object { $_.Quit() }; Out-Json $true }
  default { throw "unknown action $Action" }
}

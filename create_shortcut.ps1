$desktop = [Environment]::GetFolderPath("Desktop")
$target = Join-Path $PSScriptRoot "offline-roleplay-engine.exe"
$icon = Join-Path $PSScriptRoot "src-tauri\icons\icon.ico"
$workDir = $PSScriptRoot

$wsh = New-Object -ComObject WScript.Shell
$sc = $wsh.CreateShortcut("$desktop\Offline Roleplay Engine.lnk")
$sc.TargetPath = $target
$sc.WorkingDirectory = $workDir
$sc.IconLocation = "$icon,0"
$sc.Description = "Offline Roleplay Engine"
$sc.Save()

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class ShellRefresh {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, int uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@
[ShellRefresh]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

Write-Host "Shortcut updated successfully with high-resolution icon!"

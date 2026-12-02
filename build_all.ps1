$cargoBin = "$env:USERPROFILE\.cargo\bin"
if ($env:PATH -notlike "*$cargoBin*") {
    $env:PATH = "$cargoBin;$env:PATH"
}

# Find llvm-mingw if needed
$mingwPaths = Get-ChildItem -Path "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter "clang.exe" -ErrorAction SilentlyContinue
if ($mingwPaths) {
    $mingwBin = $mingwPaths[0].DirectoryName
    if ($env:PATH -notlike "*$mingwBin*") {
        $env:PATH = "$mingwBin;$env:PATH"
    }
}

Write-Host "PATH configured. Rustc version:"
& rustc --version
& cargo --version

Set-Location "$PSScriptRoot\src-tauri"
Write-Host "Starting cargo build..."
& cargo build --target x86_64-pc-windows-gnullvm
$buildStatus = $LASTEXITCODE

if ($buildStatus -eq 0) {
    Write-Host "[✓] Build succeeded!" -ForegroundColor Green
    Stop-Process -Name "offline-roleplay-engine" -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 250
    Copy-Item "$PSScriptRoot\src-tauri\target\x86_64-pc-windows-gnullvm\debug\offline-roleplay-engine.exe" "$PSScriptRoot\offline-roleplay-engine.exe" -Force
    # Refresh shortcut
    & powershell -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\create_shortcut.ps1"
} else {
    Write-Host "[✗] Build failed with exit code $buildStatus" -ForegroundColor Red
}
exit $buildStatus

$cargoBin = "$env:USERPROFILE\.cargo\bin"
if ($env:PATH -notlike "*$cargoBin*") {
    $env:PATH = "$cargoBin;$env:PATH"
}
$mingwPaths = Get-ChildItem -Path "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Recurse -Filter "clang.exe" -ErrorAction SilentlyContinue
if ($mingwPaths) {
    $mingwBin = $mingwPaths[0].DirectoryName
    if ($env:PATH -notlike "*$mingwBin*") {
        $env:PATH = "$mingwBin;$env:PATH"
    }
}

Set-Location "$PSScriptRoot\src-tauri"
& cargo test --target x86_64-pc-windows-gnullvm

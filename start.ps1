# ==============================================================================
# Offline Roleplay Engine - One-Click Launcher
# ==============================================================================

Write-Host "========================================================" -ForegroundColor Cyan
Write-Host "      Offline Roleplay Engine - Letta Memory Engine     " -ForegroundColor Magenta
Write-Host "========================================================" -ForegroundColor Cyan

$lmsExe = "$env:USERPROFILE\.lmstudio\bin\lms.exe"
$lmStudioApp = "C:\Program Files\LM Studio\LM Studio.exe"
$modelId = "gemma-4-26b-a4b-abliterated"

# 1. Check if LM Studio port 1234 is listening
$port = 1234
$lmStudioListening = $false
try {
    $tcp = New-Object System.Net.Sockets.TcpClient
    $tcp.Connect("127.0.0.1", $port)
    $lmStudioListening = $true
    $tcp.Close()
} catch {}

if (!$lmStudioListening) {
    Write-Host "[*] LM Studio not running on port 1234. Starting LM Studio..." -ForegroundColor Yellow
    if (Test-Path $lmStudioApp) {
        Start-Process -FilePath $lmStudioApp
        Start-Sleep -Seconds 4
    }
    if (Test-Path $lmsExe) {
        & $lmsExe server start --port 1234 --cors | Out-Null
        Start-Sleep -Seconds 2
    }
}

# 2. Verify model is loaded
if (Test-Path $lmsExe) {
    $loaded = & $lmsExe ps
    if ($loaded -notmatch $modelId) {
        Write-Host "[*] Loading $modelId (optimal RTX 3050 offload with 16k context)..." -ForegroundColor Cyan
        & $lmsExe load $modelId --gpu 0.20 -c 16384 -y --identifier $modelId | Out-Null
    }
    Write-Host "[✓] Uncensored Gemma 4 26B-A4B active on port 1234!" -ForegroundColor Green
}

# 3. Stop any frozen zombie instances
$existing = Get-Process -Name "offline-roleplay-engine" -ErrorAction SilentlyContinue
if ($existing) {
    Write-Host "[*] Offline Roleplay Engine is already running (PID: $($existing[0].Id))." -ForegroundColor Green
    exit 0
}

# 4. Launch Desktop Client
$exePath = "$PSScriptRoot\offline-roleplay-engine.exe"
if (!(Test-Path $exePath)) {
    $exePath = "$PSScriptRoot\src-tauri\target\x86_64-pc-windows-gnullvm\debug\offline-roleplay-engine.exe"
}

Write-Host "[*] Launching Offline Roleplay Engine desktop application..." -ForegroundColor Cyan
explorer.exe $exePath
Write-Host "[✓] Offline Roleplay Engine is running!" -ForegroundColor Green

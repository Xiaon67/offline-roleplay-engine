$targetDir = Join-Path $env:USERPROFILE ".lmstudio\models\DuoNeural\Gemma-4-26B-A4B-Abliterated-GGUF"
if (!(Test-Path $targetDir)) {
    New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
}
$targetFile = Join-Path $targetDir "Gemma-4-26B-A4B-Abliterated.Q3_K_M.gguf"
$url = "https://huggingface.co/DuoNeural/Gemma-4-26B-A4B-Abliterated-GGUF/resolve/main/Gemma-4-26B-A4B-Abliterated.Q3_K_M.gguf"

Write-Host "=========================================================="
Write-Host " Downloading Uncensored Gemma 4 26B-A4B (Q3_K_M - 12.4 GB)"
Write-Host " Target: $targetFile"
Write-Host "=========================================================="

& curl.exe -L -C - --retry 10 --retry-delay 3 -o $targetFile $url

# Runs the GUI smoke test on Windows and records an MP4 artifact.
$ErrorActionPreference = "Stop"

$binary = if ($env:STOCHOGRAM_BIN) { $env:STOCHOGRAM_BIN } else { "target\debug\stochogram.exe" }
$fixture = if ($env:STOCHOGRAM_SMOKE_FIXTURE) { $env:STOCHOGRAM_SMOKE_FIXTURE } else { "fixtures\smoke.stochogram" }
$artifactsDir = if ($env:STOCHOGRAM_SMOKE_ARTIFACTS) { $env:STOCHOGRAM_SMOKE_ARTIFACTS } else { "artifacts" }

if (-not (Test-Path -PathType Leaf $binary)) {
    Write-Error "binary not found: $binary"
    exit 1
}
if (-not (Test-Path -PathType Leaf $fixture)) {
    Write-Error "fixture not found: $fixture"
    exit 1
}
New-Item -ItemType Directory -Force $artifactsDir | Out-Null
$videoPath = Join-Path $artifactsDir "smoke-windows.mp4"

if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    choco install ffmpeg --no-progress -y
    $env:Path = [System.Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path", "User")
}

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = "ffmpeg"
$psi.Arguments = "-y -loglevel warning -f gdigrab -framerate 15 -i desktop -c:v libx264 -pix_fmt yuv420p -movflags +faststart `"$videoPath`""
$psi.RedirectStandardInput = $true
$psi.UseShellExecute = $false
$ffmpeg = [System.Diagnostics.Process]::Start($psi)
Start-Sleep -Seconds 2

$app = Start-Process -FilePath $binary -ArgumentList @("smoke", $fixture) -PassThru -Wait
$status = $app.ExitCode

Start-Sleep -Seconds 2
$ffmpeg.StandardInput.WriteLine("q")
$ffmpeg.StandardInput.Flush()
$ffmpeg.WaitForExit(30000) | Out-Null
exit $status

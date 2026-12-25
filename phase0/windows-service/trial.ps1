# Tries what docs/windows-service.md rests on, on a real PC. Throwaway.
#
#   powershell -ExecutionPolicy Bypass -File phase0\windows-service\trial.ps1 -Install
#
#   -Install  builds the trial and puts it in as a service that starts with
#             Windows. Asks for an administrator's yes.
#   -Report   gathers what it found into one file. Needs no administrator.
#   -Remove   gathers it too, then takes the service and its folder away.
#
# The service has all rights on this PC. It takes nothing from the network, and
# asks only the router for its card's address. On the sign-in and the lock screen
# it takes pictures, shows a sign, moves the pointer, and presses Space and one
# digit, which it wipes. It never presses Enter. The pictures stay on this PC.
param(
    [switch]$Install,
    [switch]$Report,
    [switch]$Remove,
    # For the second half, which runs as administrator.
    [switch]$Elevated,
    [string]$From
)

$ErrorActionPreference = 'Stop'
$name = 'farhand-trial'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$place = Join-Path $env:ProgramFiles $name
$result = Join-Path $repo 'target\farhand-trial'
$ready = Join-Path $repo 'target\trial-ready'

function Stop-Here([string]$Text) {
    Write-Host $Text -ForegroundColor Red
    exit 1
}

function Test-Service { [bool](Get-Service -Name $name -ErrorAction SilentlyContinue) }

function Invoke-Elevated([string]$Words) {
    $line = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Elevated $Words"
    try {
        $run = Start-Process -FilePath powershell.exe -ArgumentList $line -Verb RunAs -Wait -PassThru
    } catch {
        Stop-Here 'Without an administrator''s yes this can''t go on. Nothing was changed.'
    }
    return $run.ExitCode
}

# --- As administrator -------------------------------------------------------

function Remove-Trial {
    if (Test-Service) {
        Stop-Service -Name $name -Force
        & sc.exe delete $name | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Windows didn't remove the service (code $LASTEXITCODE)." }
    }
    # The helper needs a moment to end after its service.
    foreach ($try in 1..20) {
        if (-not (Test-Path -LiteralPath $place)) { return }
        Remove-Item -LiteralPath $place -Recurse -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 500
    }
    if (Test-Path -LiteralPath $place) { throw "$place can't be removed. Restart the PC and run -Remove again." }
}

if ($Elevated) {
    try {
        Remove-Trial
        if ($Install) {
            New-Item -ItemType Directory -Path $place | Out-Null
            Copy-Item -Path (Join-Path $From '*') -Destination $place
            $line = '"' + (Join-Path $place "$name.exe") + '" service'
            New-Service -Name $name -BinaryPathName $line -StartupType Automatic -DisplayName 'farhand trial' -Description 'Throwaway test of farhand on the sign-in and the lock screen. trial.ps1 -Remove takes it away.' | Out-Null
            Start-Service -Name $name
        }
        exit 0
    } catch {
        Write-Host $_ -ForegroundColor Red
        if ($Install) { try { Remove-Trial } catch { Write-Host $_ -ForegroundColor Red } }
        Read-Host 'Press Enter to close' | Out-Null
        exit 1
    }
}

# --- As yourself ------------------------------------------------------------

function Find-FFmpeg {
    $folders = @($env:FFMPEG_DIR) + @(Get-Item -ErrorAction SilentlyContinue -Path @(
            (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\Gyan.FFmpeg.Shared_*\ffmpeg-*'),
            (Join-Path $env:ProgramFiles 'WinGet\Packages\Gyan.FFmpeg.Shared_*\ffmpeg-*')
        ) | ForEach-Object FullName)
    $folders | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ 'include\libavcodec\avcodec.h')) } | Select-Object -Last 1
}

function Build-Trial {
    $env:PATH = "$(Join-Path $env:USERPROFILE '.cargo\bin');$env:PATH"
    if (-not (Get-Command cargo.exe -ErrorAction SilentlyContinue)) { Stop-Here 'This needs Rust. scripts\windows.ps1 says how to get it.' }
    $env:FFMPEG_DIR = Find-FFmpeg
    if (-not $env:FFMPEG_DIR) { Stop-Here 'This needs FFmpeg. scripts\windows.ps1 says how to get it.' }
    if (-not $env:LIBCLANG_PATH) { $env:LIBCLANG_PATH = Join-Path $env:ProgramFiles 'LLVM\bin' }
    if (-not $env:RUSTUP_TOOLCHAIN) { $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc' }

    $env:CARGO_TARGET_DIR = Join-Path $repo 'target\trial'
    & cargo.exe build --release --locked --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { Stop-Here 'The trial can''t be built. What cargo said is above.' }
    $env:CARGO_TARGET_DIR = Join-Path $repo 'target'
    & cargo.exe build --release --locked --manifest-path (Join-Path $repo 'Cargo.toml') -p farhand-media --example check_media
    if ($LASTEXITCODE -ne 0) { Stop-Here 'The encoders'' check can''t be built. What cargo said is above.' }

    if (Test-Path -LiteralPath $ready) { Remove-Item -LiteralPath $ready -Recurse -Force }
    New-Item -ItemType Directory -Path $ready | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo "target\trial\release\$name.exe") -Destination $ready
    Copy-Item -LiteralPath (Join-Path $repo 'target\release\examples\check_media.exe') -Destination $ready
    foreach ($part in 'avcodec', 'avutil', 'swresample', 'swscale') {
        Copy-Item -Path (Join-Path $env:FFMPEG_DIR "bin\$part-*.dll") -Destination $ready
    }
}

function Save-Report {
    if (-not (Test-Path -LiteralPath $place)) { Stop-Here 'The trial isn''t installed.' }
    New-Item -ItemType Directory -Path $result -Force | Out-Null
    Get-ChildItem -LiteralPath $place | Where-Object { $_.Extension -in '.txt', '.bmp' } |
        Copy-Item -Destination $result -Force
    Write-Host 'What it found is here:' -ForegroundColor Green
    Write-Host "  $result"
    Write-Host 'report.txt and encoders.txt hold no names. The pictures show your sign-in screen.'
}

if ($Install) {
    Build-Trial
    # A new one starts with an empty folder.
    if (Test-Path -LiteralPath (Join-Path $place 'report.txt')) { Save-Report }
    if ((Invoke-Elevated "-Install -From `"$ready`"") -ne 0) { Stop-Here 'The trial isn''t installed. Its other window said why.' }
    Write-Host ''
    Write-Host 'The trial runs. phase0\README.md says what to do now.' -ForegroundColor Green
} elseif ($Report) {
    Save-Report
} elseif ($Remove) {
    if (Test-Path -LiteralPath $place) { Save-Report } elseif (-not (Test-Service)) { Stop-Here 'The trial isn''t installed.' }
    if ((Invoke-Elevated '-Remove') -ne 0) { Stop-Here 'The trial isn''t gone yet. Its other window said why.' }
    Write-Host 'The trial is gone.' -ForegroundColor Green
} else {
    Write-Host 'Say -Install, -Report or -Remove. The top of this file says what each does.'
}

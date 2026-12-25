# Builds farhand on this PC and puts it into one folder with what it needs.
#
#   powershell -ExecutionPolicy Bypass -File scripts\windows.ps1
#
#   -Check      also tries this PC's graphics card, screen and sound, and
#               writes what it found into one file
#   -Uninstall  takes away what this script put here
#
# It installs no other program. What is missing it names, with the command
# that gets it. Works in Windows PowerShell 5.1 and in PowerShell 7.
param(
    [switch]$Check,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$place = Join-Path $env:LOCALAPPDATA 'Programs\farhand'
$program = Join-Path $place 'farhand.exe'
$data = Join-Path $env:LOCALAPPDATA 'farhand'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'farhand.lnk'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# The parts of FFmpeg that farhand uses.
$parts = 'avcodec', 'avutil', 'swresample', 'swscale'

function Stop-Here([string]$Text) {
    Write-Host $Text -ForegroundColor Red
    exit 1
}

function Find-First([string[]]$Paths) {
    foreach ($path in $Paths) {
        if ($path -and (Test-Path -LiteralPath $path)) { return $path }
    }
}

# --- What building needs ----------------------------------------------------

function Test-Rust {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $bin = Join-Path $cargoHome 'bin'
    # A terminal that was open when Rust was installed doesn't know it yet.
    if (Test-Path -LiteralPath $bin) { $env:PATH = "$bin;$env:PATH" }
    if (-not (Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
        return 'Rust', 'winget install --id Rustlang.Rustup --exact'
    }
    $about = (& rustc.exe -vV) -join "`n"
    $update = 'rustup update stable'
    if ($about -notmatch 'host: \S+-windows-msvc') {
        if (-not (Get-Command rustup.exe -ErrorAction SilentlyContinue)) {
            return 'Rust from rustup, which can get the one for Microsoft''s linker', 'winget install --id Rustlang.Rustup --exact'
        }
        # Another one may be the default here for other projects, and stays it:
        # the right one is picked for this run alone.
        $names = & rustup.exe toolchain list | ForEach-Object { ($_ -split ' ')[0] }
        $name = $names | Where-Object { $_ -match '^stable-\S+-windows-msvc$' } | Select-Object -First 1
        if (-not $name) {
            return 'Rust for Microsoft''s linker, beside the one that is there', 'rustup toolchain install stable-msvc'
        }
        $env:RUSTUP_TOOLCHAIN = $name
        $about = (& rustc.exe -vV) -join "`n"
        $update = "rustup update $name"
    }
    $wanted = [regex]::Match((Get-Content -Raw (Join-Path $repo 'Cargo.toml')), 'rust-version = "([\d.]+)"').Groups[1].Value
    $have = [regex]::Match($about, 'release: (\d+\.\d+)').Groups[1].Value
    if ([version]$have -lt [version]$wanted) {
        return "Rust $wanted or newer (this is $have)", $update
    }
}

function Test-Linker {
    $where = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $studio = $null
    if (Test-Path -LiteralPath $where) {
        $studio = & $where -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    }
    $kit = Get-Item -Path (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Lib\*\um\x64\kernel32.lib') -ErrorAction SilentlyContinue
    if (-not $studio -or -not $kit) {
        return 'Microsoft''s C++ build tools and the Windows SDK (about 7 GB)', 'winget install --id Microsoft.VisualStudio.2022.BuildTools --exact --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
    }
    $script:studio = @($studio)[0]
}

function Test-FFmpegFolder([string]$Folder) {
    if (-not $Folder) { return $false }
    $dll = Get-Item -Path (Join-Path $Folder 'bin\avcodec-*.dll') -ErrorAction SilentlyContinue
    return [bool]$dll -and
        (Test-Path -LiteralPath (Join-Path $Folder 'include\libavcodec\avcodec.h')) -and
        (Test-Path -LiteralPath (Join-Path $Folder 'lib\avcodec.lib'))
}

function Test-FFmpeg {
    if (-not (Test-FFmpegFolder $env:FFMPEG_DIR)) {
        # Where winget unpacks it, for one person or for all.
        $folders = Get-Item -ErrorAction SilentlyContinue -Path @(
            (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\Gyan.FFmpeg.Shared_*\ffmpeg-*'),
            (Join-Path $env:ProgramFiles 'WinGet\Packages\Gyan.FFmpeg.Shared_*\ffmpeg-*')
        )
        # The newest: after an update the old one may still be there.
        $found = $folders | Where-Object { Test-FFmpegFolder $_.FullName } |
            Sort-Object { [version]([regex]::Match("$($_.Name) 0.0", '\d+\.\d+').Value) } |
            Select-Object -Last 1
        if ($found) { $env:FFMPEG_DIR = $found.FullName }
    }
    if (-not (Test-FFmpegFolder $env:FFMPEG_DIR)) {
        return 'FFmpeg with the files for building', 'winget install --id Gyan.FFmpeg.Shared --exact'
    }
    # FFmpeg 8. AMD's encoder needs it, and the older ones were never tried.
    $dll = Get-Item -Path (Join-Path $env:FFMPEG_DIR 'bin\avcodec-*.dll') | Select-Object -First 1
    if ([int]($dll.BaseName -replace '\D') -lt 62) {
        return "FFmpeg 8 or newer (not the one in $env:FFMPEG_DIR)", 'winget upgrade --id Gyan.FFmpeg.Shared --exact'
    }
}

function Test-Clang {
    $folder = Find-First @(
        $env:LIBCLANG_PATH,
        (Join-Path $env:ProgramFiles 'LLVM\bin'),
        $(if ($script:studio) { Join-Path $script:studio 'VC\Tools\Llvm\x64\bin' })
    )
    if (-not $folder -or -not (Test-Path -LiteralPath (Join-Path $folder 'libclang.dll'))) {
        return 'LLVM, which reads FFmpeg''s headers', 'winget install --id LLVM.LLVM --exact'
    }
    $env:LIBCLANG_PATH = $folder
}

function Assert-Tools {
    $missing = @()
    foreach ($test in 'Test-Rust', 'Test-Linker', 'Test-FFmpeg', 'Test-Clang') {
        $answer = @(& $test)
        if ($answer.Count -eq 2) { $missing += , $answer }
    }
    if ($missing.Count -eq 0) { return }
    Write-Host 'This PC still needs:' -ForegroundColor Yellow
    foreach ($thing in $missing) {
        Write-Host ''
        Write-Host "  $($thing[0])"
        Write-Host "    $($thing[1])" -ForegroundColor Cyan
    }
    Write-Host ''
    Stop-Here 'Run these commands, then this script again.'
}

function Invoke-Cargo([string[]]$Words) {
    & cargo.exe @Words
    if ($LASTEXITCODE -ne 0) { Stop-Here "cargo $($Words -join ' ') failed. What it said is above." }
}

# --- Putting it there and taking it away ------------------------------------

function Get-Running {
    Get-Process -Name farhand -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $program }
}

# Ends the farhand in our folder as its own button does. Whether it ran.
function Stop-Farhand {
    if (-not (Get-Running)) { return $false }
    Start-Process -FilePath $program -ArgumentList 'quit' -Wait
    for ($i = 0; $i -lt 50 -and (Get-Running); $i++) { Start-Sleep -Milliseconds 200 }
    if (Get-Running) {
        Stop-Here 'farhand is still running. Quit it with its icon next to the clock, then run this again.'
    }
    return $true
}

function Remove-Libraries {
    foreach ($part in $parts) {
        Remove-Item -Path (Join-Path $place "$part-*.dll") -ErrorAction SilentlyContinue
    }
}

function Install-Farhand([string]$Built) {
    $ran = Stop-Farhand
    New-Item -ItemType Directory -Force -Path $place | Out-Null
    # Those of an older FFmpeg have other names and would stay.
    Remove-Libraries
    Copy-Item -LiteralPath $Built -Destination $program -Force
    foreach ($part in $parts) {
        $dll = Get-Item -Path (Join-Path $env:FFMPEG_DIR "bin\$part-*.dll")
        if (-not $dll) { Stop-Here "There is no $part-*.dll in $env:FFMPEG_DIR\bin." }
        # Windows looks next to a program first, so it needs no PATH.
        Copy-Item -LiteralPath $dll.FullName -Destination $place -Force
    }
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($menu)
    $link.TargetPath = $program
    $link.WorkingDirectory = $place
    $link.Description = 'Control your own devices from each other'
    $link.Save()

    # Without the PATH that this terminal has, as it will start later.
    $path = $env:PATH
    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
    try {
        $try = Start-Process -FilePath $program -ArgumentList '--version' -Wait -PassThru
    } finally {
        $env:PATH = $path
    }
    if ($try.ExitCode -ne 0) { Stop-Here "$program doesn't start (code $($try.ExitCode))." }
    if ($ran) { Start-Process -FilePath $program -ArgumentList '--background' }
}

# Windows asks about its firewall when farhand first starts. Someone who closes
# that question gets a rule that blocks farhand, and is never asked again. And
# a yes counts only for private networks, while Windows takes many a new one
# for public. Only an administrator can change either, so this names the
# commands and runs none.
function Show-Firewall {
    $rules = @()
    $public = @()
    try {
        $rules = @(Get-NetFirewallApplicationFilter -Program $program -ErrorAction SilentlyContinue |
            Get-NetFirewallRule -ErrorAction SilentlyContinue |
            Where-Object { "$($_.Enabled)" -eq 'True' -and "$($_.Direction)" -eq 'Inbound' })
        $public = @(Get-NetConnectionProfile -ErrorAction SilentlyContinue |
            Where-Object { "$($_.NetworkCategory)" -eq 'Public' })
    } catch {
        # Without an answer the general advice below has to do.
    }
    $blocks = @($rules | Where-Object { "$($_.Action)" -eq 'Block' })
    $allows = @($rules | Where-Object { "$($_.Action)" -eq 'Allow' })
    $quoted = "'" + ($program -replace "'", "''") + "'"

    Write-Host ''
    if ($blocks.Count -gt 0) {
        Write-Host 'Windows'' firewall blocks farhand, so your devices can''t reach this PC. To let them in, in a PowerShell that runs as administrator:' -ForegroundColor Yellow
        Write-Host "  Get-NetFirewallApplicationFilter -Program $quoted | Get-NetFirewallRule | Remove-NetFirewallRule" -ForegroundColor Cyan
        Write-Host "  New-NetFirewallRule -DisplayName farhand -Direction Inbound -Program $quoted -Action Allow -Profile Private" -ForegroundColor Cyan
    } elseif ($allows.Count -eq 0) {
        Write-Host 'When farhand starts, Windows asks about its firewall. Allow private networks, or your devices can''t reach this PC.'
    }
    foreach ($network in $public) {
        Write-Host "Windows takes the network '$($network.Name)' for a public one and lets nobody in there. If it is your own, in a PowerShell that runs as administrator:" -ForegroundColor Yellow
        Write-Host "  Set-NetConnectionProfile -InterfaceIndex $($network.InterfaceIndex) -NetworkCategory Private" -ForegroundColor Cyan
    }
}

function Uninstall-Farhand {
    $null = Stop-Farhand
    if (Get-ItemProperty -Path $runKey -Name farhand -ErrorAction SilentlyContinue) {
        Remove-ItemProperty -Path $runKey -Name farhand
    }
    foreach ($file in $menu, $program) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    if (Test-Path -LiteralPath $place) {
        Remove-Libraries
        # Anything else in there isn't ours.
        if (-not (Get-ChildItem -LiteralPath $place -Force)) { Remove-Item -LiteralPath $place }
    }
    Write-Host 'farhand is gone from this PC.'
    if (Test-Path -LiteralPath $data) {
        Write-Host 'Its key, paired devices and settings are still there, for the next time. To delete them too:'
        Write-Host "  Remove-Item -Recurse '$data'" -ForegroundColor Cyan
    }
}

# --- The hardware checks ----------------------------------------------------

$notes = New-Object System.Collections.Generic.List[string]

function Add-Note([string]$Text) {
    Write-Host $Text
    $notes.Add($Text)
}

# Through cmd, because Windows PowerShell takes what a program writes to its
# error output for an error of its own.
function Invoke-Noted([string]$Title, [string]$Words) {
    Add-Note ''
    Add-Note "== $Title"
    & cmd.exe /d /c "cargo $Words 2>&1" | ForEach-Object { Add-Note "$_" }
    if ($LASTEXITCODE -ne 0) { Add-Note "(ended with code $LASTEXITCODE)" }
}

function Invoke-Checks {
    $env:PATH = "$env:FFMPEG_DIR\bin;$env:PATH"
    Write-Host ''
    Write-Host 'Building the checks...'
    Invoke-Cargo 'build', '--release', '--locked', '-p', 'farhand-media', '--example', 'check_media'
    Invoke-Cargo 'build', '--release', '--locked', '-p', 'farhand-desktop', '--example', 'check_screen'
    Invoke-Cargo 'test', '--release', '--locked', '--no-run', '-p', 'farhand-windows', '--test', 'look_and_listen'
    Invoke-Cargo 'test', '--release', '--locked', '--no-run', '-p', 'farhand-media', '--lib'

    Write-Host ''
    Write-Host 'The next two minutes use the screen and the speakers: the pointer moves and a tone plays.' -ForegroundColor Yellow
    Write-Host 'Stop any music, and leave the mouse alone until this says it is done.' -ForegroundColor Yellow
    Read-Host 'Press Enter to begin' | Out-Null

    $encoding = [Console]::OutputEncoding
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
    try {
        $windows = Get-CimInstance Win32_OperatingSystem
        Add-Note 'farhand on Windows'
        Add-Note "$($windows.Caption) $($windows.Version)"
        foreach ($card in Get-CimInstance Win32_VideoController) {
            Add-Note "$($card.Name), driver $($card.DriverVersion), $($card.CurrentHorizontalResolution)x$($card.CurrentVerticalResolution) at $($card.CurrentRefreshRate) Hz"
        }
        Add-Note "$(Split-Path -Leaf $env:FFMPEG_DIR)"
        Invoke-Noted 'The screen, as farhand sends it' 'run -q --release --locked -p farhand-desktop --example check_screen'
        Invoke-Noted 'Encoders and decoders' 'run -q --release --locked -p farhand-media --example check_media'
        Invoke-Noted 'The graphics card''s own memory' 'test -q --release --locked -p farhand-media --lib -- --nocapture --test-threads=1 d3d11'
        Invoke-Noted 'Capture and sound' 'test -q --release --locked -p farhand-windows --test look_and_listen -- --include-ignored --nocapture --test-threads=1'
    } finally {
        [Console]::OutputEncoding = $encoding
    }
    $file = Join-Path $repo 'target\farhand-check-windows.txt'
    [IO.File]::WriteAllLines($file, $notes)
    Write-Host ''
    Write-Host 'Done. If a check failed, open an issue with this file:' -ForegroundColor Green
    Write-Host "  $file"
}

# --- Here it begins ---------------------------------------------------------

if ($Uninstall) {
    Uninstall-Farhand
    exit 0
}
Push-Location -LiteralPath $repo
try {
    Assert-Tools
    # Where it is built, whatever cargo's own settings say.
    $env:CARGO_TARGET_DIR = Join-Path $repo 'target'
    Write-Host "Building farhand with $env:FFMPEG_DIR. The first time takes some minutes."
    Invoke-Cargo 'build', '--release', '--locked', '-p', 'farhand-desktop'
    Install-Farhand (Join-Path $repo 'target\release\farhand.exe')
    Write-Host ''
    Write-Host 'farhand is ready: it is in the Start menu, and here:' -ForegroundColor Green
    Write-Host "  $program"
    Show-Firewall
    if ($Check) {
        Invoke-Checks
    } else {
        Write-Host 'To try this PC''s graphics card, screen and sound, run this script with -Check.'
    }
} finally {
    Pop-Location
}

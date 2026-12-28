# Builds the Android app, installs it on the phone that is plugged in, and
# gives it the rights that Android's settings can't.
#
#   powershell -ExecutionPolicy Bypass -File scripts\android.ps1
#
#   ... android.ps1 helper     after the phone restarted: only the helper
#   ... android.ps1 trust      let the phone start it by itself from now on
#   ... android.ps1 status     what the phone allows now
#   ... android.ps1 uninstall  put the phone back and remove the app
#
# It installs nothing on this computer but what Gradle fetches for the build.
# What is missing it names, with the command that gets it.
param(
    [ValidateSet('install', 'helper', 'trust', 'status', 'uninstall')]
    [string]$What = 'install'
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$app = 'com.yrfns.farhand'
$there = '/data/local/tmp/farhand-setup.sh'

function Stop-Here([string]$Text) {
    Write-Host $Text -ForegroundColor Red
    exit 1
}

# The first of these folders that has this file in it.
function Find-With([string]$File, [string[]]$Folders) {
    foreach ($folder in $Folders) {
        if ($folder -and (Test-Path -LiteralPath (Join-Path $folder $File))) { return $folder }
    }
}

function Get-Sdk {
    $written = $null
    $properties = Join-Path $repo 'android\local.properties'
    if (Test-Path -LiteralPath $properties) {
        $line = Get-Content -LiteralPath $properties | Where-Object { $_ -match '^sdk\.dir=' } | Select-Object -Last 1
        # That file writes a backslash as two, and a colon with one before it.
        if ($line) { $written = $line.Substring(8) -replace '\\([\\:])', '$1' }
    }
    Find-With 'platform-tools' @($written, $env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $env:LOCALAPPDATA 'Android\Sdk'))
}

function Get-Adb([string]$Sdk) {
    if ($Sdk) { return Join-Path $Sdk 'platform-tools\adb.exe' }
    $found = Get-Command adb.exe -ErrorAction SilentlyContinue
    if ($found) { return $found.Source }
    Stop-Here 'adb is missing: winget install --id Google.PlatformTools --exact'
}

function Assert-Tools([string]$Sdk) {
    $missing = @()
    $gradle = Get-Content -Raw (Join-Path $repo 'android\app\build.gradle.kts')
    $ndk = [regex]::Match($gradle, 'val newestNdk = "([^"]+)"').Groups[1].Value

    # The one inside Android Studio will do.
    $onPath = Get-Command java.exe -ErrorAction SilentlyContinue
    $java = Find-With 'java.exe' @(
        $(if ($env:JAVA_HOME) { Join-Path $env:JAVA_HOME 'bin' }),
        (Join-Path $env:ProgramFiles 'Android\Android Studio\jbr\bin'),
        $(if ($onPath) { Split-Path -Parent $onPath.Source })
    )
    # The version in the program itself: java -version writes to its error output.
    if (-not $java -or (Get-Item -LiteralPath (Join-Path $java 'java.exe')).VersionInfo.FileMajorPart -lt 17) {
        $missing += 'A JDK, 17 or newer:', '  winget install --id EclipseAdoptium.Temurin.21.JDK --exact'
    } elseif (Test-Path -LiteralPath (Join-Path $java '..\lib')) {
        $env:JAVA_HOME = Split-Path -Parent $java
    }

    if (-not $Sdk) {
        $missing += 'Android''s SDK. Then start Android Studio once, which fetches it:', '  winget install --id Google.AndroidStudio --exact'
    } elseif (-not (Test-Path -LiteralPath (Join-Path $Sdk "ndk\$ndk\toolchains\llvm\prebuilt"))) {
        $manager = Join-Path $Sdk 'cmdline-tools\latest\bin\sdkmanager.bat'
        $missing += 'Android''s NDK, which links the Rust part:'
        if (Test-Path -LiteralPath $manager) {
            $missing += "  & '$manager' --licenses", "  & '$manager' 'platform-tools' 'ndk/$ndk'"
        } else {
            $missing += '  In Android Studio: Settings, Android SDK, SDK Tools. Tick "Show Package Details",', "  then NDK (Side by side) $ndk and Android SDK Command-line Tools."
        }
    }

    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $bin = Join-Path $cargoHome 'bin'
    if (Test-Path -LiteralPath $bin) { $env:PATH = "$bin;$env:PATH" }
    if (-not (Get-Command rustc.exe -ErrorAction SilentlyContinue)) {
        $missing += 'Rust:', '  winget install --id Rustlang.Rustup --exact', '  rustup target add aarch64-linux-android'
    } else {
        $target = Join-Path (& rustc.exe --print sysroot) 'lib\rustlib\aarch64-linux-android\lib'
        if (-not (Test-Path -LiteralPath $target)) {
            $missing += 'Rust for the phone:', '  rustup target add aarch64-linux-android'
        }
    }
    if ($missing.Count -gt 0) {
        $missing | ForEach-Object { Write-Host $_ }
        Stop-Here 'Get what is named above, then run this script again.'
    }
}

# One phone, plugged in, that trusts this computer.
function Assert-Phone {
    $list = @(& $adb devices | Select-Object -Skip 1 | Where-Object { $_.Trim() })
    $ready = @($list | Where-Object { $_ -match '\tdevice$' })
    if ($env:ANDROID_SERIAL -and ($ready | Where-Object { $_.StartsWith("$env:ANDROID_SERIAL`t") })) { return }
    if ($list.Count -eq 0) {
        Stop-Here 'No phone is there. On the phone: Settings, About, tap the build number seven times, then Developer options, USB debugging. Then plug it in.'
    }
    if ($list -match 'unauthorized') { Stop-Here 'Unlock the phone and allow this computer, then run this again.' }
    if ($ready.Count -eq 0) { Stop-Here "The phone isn't ready: $list" }
    if ($ready.Count -gt 1) {
        $list | ForEach-Object { Write-Host $_ }
        Stop-Here 'More than one phone is there. Say which with the first word of its line: $env:ANDROID_SERIAL = ''...'''
    }
}

# Whether it worked.
function Invoke-OnPhone([string]$Word) {
    & $adb push (Join-Path $repo 'android\scripts\farhand-setup.sh') $there | Out-Null
    if ($LASTEXITCODE -ne 0) { Stop-Here 'The phone took no file.' }
    & $adb shell sh $there $Word | Out-Host
    return $LASTEXITCODE -eq 0
}

# ADB comes back a moment after it was told to listen elsewhere.
function Wait-Adb {
    Start-Sleep -Seconds 2
    & $adb wait-for-device
}

# Only while ADB listens on a port does Android ask about a key that comes from
# the phone itself. Whoever is in the same network could have it ask about
# theirs, so the phone leaves its networks meanwhile.
function Set-Trust {
    $port = 5555
    if ("$(& $adb get-serialno)" -match ':') { Stop-Here 'Plug the phone in with a cable for this.' }
    $trusted = $false
    try {
        if (-not (Invoke-OnPhone 'trust')) { exit 1 }
        & $adb tcpip $port | Out-Host
        Wait-Adb
        Write-Host ''
        Write-Host 'The phone now asks whether to allow USB debugging. This time the "computer" is farhand on'
        Write-Host 'the phone itself. Tick "Always allow from this computer", then press Allow.'
        & $adb shell sh $there key $port | Out-Host
        $trusted = $LASTEXITCODE -eq 0
    } finally {
        # However this ends. The phone goes back into its networks after it.
        Wait-Adb
        & $adb usb | Out-Host
        # An ADB that was still restarting took no orders.
        $closed = $LASTEXITCODE -eq 0
        Wait-Adb
        if ($closed) {
            & $adb shell sh $there online | Out-Host
        } else {
            Write-Host "Port 5555 may still be open, so the phone stays out of its networks. Restart the phone,"
            Write-Host 'then run this again with the word helper.'
        }
    }
    if (-not $closed) { exit 1 }
    if (-not $trusted) { Stop-Trust }
    Write-Host ''
    Write-Host 'If the phone asks about wireless debugging on this network, tick "Always allow" and press Allow.'
    & $adb shell sh $there return | Out-Host
    if ($LASTEXITCODE -ne 0) { Stop-Trust }
}

# The helper ended when ADB listened elsewhere.
function Stop-Trust {
    & $adb shell sh $there helper | Out-Host
    Stop-Here "The phone can't start it by itself yet. Run this again with the word trust."
}

$sdk = Get-Sdk
if ($What -eq 'install') { Assert-Tools $sdk }
$adb = Get-Adb $sdk
Assert-Phone
switch ($What) {
    'install' {
        Write-Host 'Building the app. The first time takes some minutes.'
        $env:ANDROID_HOME = $sdk
        Push-Location -LiteralPath (Join-Path $repo 'android')
        try {
            # A debug build has the Rust part unoptimised, which is much too slow.
            & .\gradlew.bat --console=plain installRelease
            if ($LASTEXITCODE -ne 0) { Stop-Here 'The build failed. What it said is above.' }
        } finally {
            Pop-Location
        }
        if (-not (Invoke-OnPhone 'setup')) { exit 1 }
        Write-Host ''
        Write-Host 'farhand is on the phone. Open it there and pair it with your other devices.' -ForegroundColor Green
        Write-Host 'After each restart of the phone, plug it in and run this script with the word helper.'
        Write-Host 'Or let the phone do that by itself: run it once with the word trust.'
    }
    'trust' { Set-Trust }
    'uninstall' {
        if (-not (Invoke-OnPhone 'undo')) { Write-Host 'Going on without that.' }
        & $adb uninstall $app
        & $adb shell rm -f $there
    }
    default {
        if (-not (Invoke-OnPhone $What)) { exit 1 }
    }
}

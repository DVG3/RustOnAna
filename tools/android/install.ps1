param(
    [string]$Apk,
    [ValidateSet("Debug", "Release")]
    [string]$Variant = "Debug",
    [string]$Adb = "D:\MyPrograms\Android\platform-tools\adb.exe",
    [switch]$Build,
    [switch]$Logs
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path

if ($Build) {
    & (Join-Path $PSScriptRoot "build.ps1") -Variant $Variant
    if ($LASTEXITCODE -ne 0) { throw "build.ps1 failed" }
}
if (-not $Apk) {
    $Apk = Join-Path $repo "dist\RustOnAna-$Variant-android-arm64.apk"
}
if (-not (Test-Path $Apk)) { throw "APK not found: $Apk. Pass -Build or -Apk." }
if (-not (Test-Path $Adb)) {
    $cmd = Get-Command adb -ErrorAction SilentlyContinue
    if ($cmd) { $Adb = $cmd.Source } else { throw "adb not found: $Adb" }
}

$devices = & $Adb devices | Select-String "device$" | Where-Object { $_ -notmatch "List of devices" }
if (-not $devices) { throw "No authorized Android device connected (adb devices is empty)." }
$serial = ($devices | Select-Object -First 1).Line.Trim() -split "\s+" | Select-Object -First 1
if ($Logs) { & $Adb -s $serial logcat -c }

Write-Host "==> Installing $Apk on $serial"
& $Adb -s $serial install -r $Apk
if ($LASTEXITCODE -ne 0) { throw "adb install failed" }

Write-Host "==> Launching com.rustonana.app"
& $Adb -s $serial shell am start -n com.rustonana.app/android.app.NativeActivity | Out-Null

if ($Logs) {
    Start-Sleep -Seconds 4
    & $Adb -s $serial logcat -d -v time RustOnAna:V AndroidRuntime:E *:S
}

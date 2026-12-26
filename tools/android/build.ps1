param(
    [ValidateSet("Debug", "Release")]
    [string]$Variant = "Debug",
    [switch]$SkipRust
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $repo

if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "D:\Android\android-sdk" }
$env:ANDROID_SDK_ROOT = $env:ANDROID_HOME

if (-not $env:ANDROID_NDK_HOME) {
    $ndkRoot = Join-Path $env:ANDROID_HOME "ndk"
    $ndk = Get-ChildItem $ndkRoot -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending | Select-Object -First 1
    if (-not $ndk) { throw "Android NDK not found under $ndkRoot" }
    $env:ANDROID_NDK_HOME = $ndk.FullName
}

$java = $null
if ($env:JAVA_HOME) {
    $candidate = Join-Path $env:JAVA_HOME "bin\java.exe"
    if (Test-Path $candidate) { $java = $candidate }
}
if (-not $java) {
    $jdk17 = Get-ChildItem "D:\Programming\Tools\jdk17" -Directory -Filter "jdk-17*" -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if ($jdk17) { $java = Join-Path $jdk17.FullName "bin\java.exe" }
}
if (-not $java) { throw "JDK 17 not found. Set JAVA_HOME to a JDK 17 installation." }
$env:JAVA_HOME = Split-Path (Split-Path $java -Parent) -Parent

# Android's ld.lld fails to open objects/version scripts under this repo's
# Unicode Windows path when rustc passes them through cargo-ndk. Build through
# a temporary ASCII subst drive (same target directory on disk) to keep every
# linker argument ASCII.
$used = @((Get-PSDrive -PSProvider FileSystem).Name)
$letter = $null
foreach ($code in 82..90) {
    $candidate = [string][char]$code
    if ($used -notcontains $candidate) { $letter = $candidate; break }
}
if (-not $letter) { throw "No free drive letter (R:..Z:) for the Android build subst drive." }
$asciiRoot = "${letter}:\"
& subst "${letter}:" $repo
if (-not (Test-Path $asciiRoot)) {
    & subst "${letter}:" /D 2>$null
    throw "Could not map $asciiRoot to $repo with subst"
}

try {
    Set-Location $asciiRoot

    if (-not $SkipRust) {
        Write-Host "==> Building Rust cdylib for arm64-v8a (release)"
        $jniDir = Join-Path $asciiRoot "android\app\src\main\jniLibs"
        New-Item -ItemType Directory -Force -Path $jniDir | Out-Null
        Get-ChildItem $jniDir -Recurse -Filter "*.so" -ErrorAction SilentlyContinue | Remove-Item -Force
        cargo ndk -t arm64-v8a -o $jniDir build --release -p anatomy-android --lib
        if ($LASTEXITCODE -ne 0) { throw "cargo ndk build failed" }
    }

    Write-Host "==> Packaging Android $Variant APK"
    $task = ":app:assemble$Variant"
    Push-Location (Join-Path $asciiRoot "android")
    try {
        & $java "-Dorg.gradle.appname=gradlew" -classpath "gradle\wrapper\gradle-wrapper.jar" `
            org.gradle.wrapper.GradleWrapperMain $task --console=plain
        if ($LASTEXITCODE -ne 0) { throw "Gradle build failed" }
    } finally {
        Pop-Location
    }
} finally {
    Set-Location $repo
    & subst "${letter}:" /D 2>$null | Out-Null
}

$built = Join-Path $repo "android\app\build\outputs\apk\$($Variant.ToLower())\app-$($Variant.ToLower()).apk"
if (-not (Test-Path $built)) { throw "APK not found: $built" }

$dist = Join-Path $repo "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$out = Join-Path $dist "RustOnAna-$Variant-android-arm64.apk"
Copy-Item $built $out -Force
$sizeMb = [math]::Round((Get-Item $out).Length / 1MB, 1)
Write-Host "APK: $out ($sizeMb MB)"

<#
Builds Tone and puts the new version at the same path, so that taskbar pins and shortcuts keep working.
Tone can stay open: the running copy is moved aside, and it then shows "Relaunch to update".

  .\tools\update.ps1              test, build and install
  .\tools\update.ps1 -SkipTests   build and install
#>
param([switch]$SkipTests, [string]$Target, [string]$Built)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Target) { $Target = Join-Path $root 'Tone.exe' }
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if (-not $Built) {
    Push-Location $root
    try {
        if (-not $SkipTests) { cargo test --quiet --workspace; if ($LASTEXITCODE) { throw 'The tests failed. Tone was not changed.' } }
        cargo build --quiet --release -p photo-app; if ($LASTEXITCODE) { throw 'The build failed. Tone was not changed.' }
    } finally { Pop-Location }
    $Built = Join-Path $root 'target\release\photo-app.exe'
}
# Copy first, then swap by renaming. Windows lets a running program be renamed, but not overwritten.
$new = "$Target.new"
Copy-Item -LiteralPath $Built -Destination $new -Force
$test = Join-Path (Split-Path $Target) 'Tone.check.exe'
Copy-Item -LiteralPath $new -Destination $test -Force
$code = 1
try { $code = (Start-Process $test '--check' -PassThru -Wait).ExitCode } catch { } finally { Remove-Item -LiteralPath $test -ErrorAction SilentlyContinue }
if ($code -ne 0) { Remove-Item -LiteralPath $new; throw 'The new version did not start correctly. Tone was not changed.' }
$old = $null
if (Test-Path -LiteralPath $Target) {
    $old = $Target -replace '\.exe$', ".old-$(Get-Date -Format yyyyMMddHHmmssfff).exe"
    Move-Item -LiteralPath $Target -Destination $old
}
try { Move-Item -LiteralPath $new -Destination $Target }
catch { if ($old) { Move-Item -LiteralPath $old -Destination $Target }; throw }
# Windows keeps a copy of the icon for this path. Tell it to read the icon again, or pins show the old one.
try {
    Add-Type -Namespace Tone -Name Shell -MemberDefinition @'
[DllImport("shell32.dll", CharSet = CharSet.Unicode)] public static extern void SHChangeNotify(int what, uint how, string path, IntPtr none);
'@
    [Tone.Shell]::SHChangeNotify(0x2000, 0x1005, $Target, [IntPtr]::Zero)
    [Tone.Shell]::SHChangeNotify(0x08000000, 0x1000, $null, [IntPtr]::Zero)
} catch { }
$open = $false
if ($old) { try { Remove-Item -LiteralPath $old } catch { $open = $true } }
if ($open) { "Updated $Target. Tone is open: click 'Relaunch to update' in its top bar, or close and open it." } else { "Updated $Target. The next start uses the new version." }

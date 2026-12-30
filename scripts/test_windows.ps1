#requires -Version 5.1
# Offline acceptance test for the published PowerShell installer and ZIP.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string] $Installer,
    [Parameter(Mandatory = $true)][string] $ArchivePath
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$installerFile = (Resolve-Path -LiteralPath $Installer).ProviderPath
$archive = (Resolve-Path -LiteralPath $ArchivePath).ProviderPath
$root = Join-Path ([IO.Path]::GetTempPath()) ("Emela Owl " + [char]0x9ce5 + [Guid]::NewGuid().ToString('N'))
$bin = Join-Path $root 'User Tools\bin'
$priorPath = $env:PATH
$priorDir = $env:EMELA_OWL_INSTALL_DIR
$names = @('emela-owl.exe', 'emela-owl-0.29.exe', 'emela-lint.exe', 'emela-lint-0.29.exe')

function Assert-OwlCommands {
    foreach ($name in $names) {
        $exe = Join-Path $bin $name
        $version = & $exe --version
        $label = if ($name.StartsWith('emela-owl')) { 'emela-owl' } else { 'emela-lint' }
        $pin = if ($name.EndsWith('-0.29.exe')) { '0.29.3' } else { '0.30.0-dev' }
        if ($LASTEXITCODE -ne 0 -or -not $version.StartsWith("$label ") -or -not $version.Contains(" (Emela $pin ")) {
            throw "Wrong version: $version"
        }
        $report = 'fn pending() { todo() }' | & $exe --official --review --json -
        if ($LASTEXITCODE -ne 1) { throw "Wrong warning exit code for $name" }
        $result = $report | ConvertFrom-Json
        if (-not $result.complete -or $result.diagnostics[0].id -ne 'EL001') { throw "Wrong diagnostics: $name" }
        $report = 'pub fn fee(n: Int) -> Int { n * 2 }' | & $exe --official --review --json -
        if ($LASTEXITCODE -ne 0 -or -not ($report | ConvertFrom-Json).complete) { throw "Clean input failed: $name" }
        $null = 'fn broken() -> Int { False }' | & $exe --json -
        if ($LASTEXITCODE -ne 2) { throw "Wrong error exit code for $name" }
    }
}

function Assert-OwlRejected([string] $Source, [string] $Expected) {
    try {
        & $installerFile -InstallDir $bin -ArchivePath $Source
    } catch {
        if ($_.Exception.Message -notmatch $Expected) { throw }
        return
    }
    throw "Expected installer rejection: $Expected"
}

function Assert-OwlOnPath {
    try {
        $env:PATH = "$bin;$priorPath"
        foreach ($name in $names) {
            $command = [IO.Path]::GetFileNameWithoutExtension($name)
            $resolved = (Get-Command -Name $command -CommandType Application | Select-Object -First 1).Source
            if ($resolved -ne (Join-Path $bin $name)) { throw "Wrong PATH lookup: $command" }
            $null = & $command --version
            if ($LASTEXITCODE -ne 0) { throw "Cannot run $command from PATH" }
        }
    } finally { $env:PATH = $priorPath }
}

function Assert-OwlUtf8 {
    $before = [Console]::OutputEncoding
    try {
        $OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $source = '# ' + [char]0x9001 + [char]0x6599 + [char]10 + 'fn pending() { todo() }'
        foreach ($name in $names) {
            $exe = Join-Path $bin $name
            $report = $source | & $exe --review --json - | ConvertFrom-Json
            if ($LASTEXITCODE -ne 1 -or $report.diagnostics[0].id -ne 'EL001' -or
                $report.diagnostics[0].location.start.byte -ne 24) { throw "Wrong UTF-8 location: $name" }
        }
    } finally { [Console]::OutputEncoding = $before }
}

try {
    [void][IO.Directory]::CreateDirectory($root)
    $env:EMELA_OWL_INSTALL_DIR = $bin
    & $installerFile -ArchivePath $archive
    Assert-OwlCommands
    if ($env:PATH -cne $priorPath) { throw 'Unexpected PATH change.' }
    Assert-OwlOnPath
    Assert-OwlUtf8
    Push-Location -LiteralPath $root
    try { & $installerFile -InstallDir '.\User Tools\bin' -ArchivePath $archive }
    finally { Pop-Location }
    Assert-OwlCommands
    if ($env:PATH -cne $priorPath) { throw 'Unexpected PATH change.' }

    $broken = Join-Path $root 'broken.zip'
    [IO.File]::Copy($archive, $broken)
    [IO.File]::AppendAllText($broken, 'corrupt')
    Assert-OwlRejected $broken 'SHA-256 mismatch'
    Assert-OwlCommands

    $userFile = Join-Path $bin 'user-file.txt'
    [IO.File]::WriteAllText($userFile, 'keep')
    Assert-OwlRejected $archive 'unmanaged'
    if ([IO.File]::ReadAllText($userFile) -ne 'keep') { throw 'User data changed.' }
    [IO.File]::Delete($userFile)

    $busy = "$bin.emela-owl.lock"
    [IO.File]::WriteAllText($busy, 'other installer')
    Assert-OwlRejected $archive 'Cannot lock'
    if ([IO.File]::ReadAllText($busy) -ne 'other installer') { throw 'Lock changed.' }
    [IO.File]::Delete($busy)

    $modified = Join-Path $bin 'THIRD-PARTY-NOTICES.txt'
    [IO.File]::WriteAllText($modified, 'local change')
    Assert-OwlRejected $archive 'Installed file changed'
    if ([IO.File]::ReadAllText($modified) -ne 'local change') { throw 'Modified file overwritten.' }
    Assert-OwlCommands
    if (Test-Path -LiteralPath $busy) { throw 'Unexpected lock left behind.' }
    $left = @(Get-ChildItem -Force -LiteralPath (Split-Path -Parent $bin) | Where-Object Name -ne 'bin')
    if ($left.Count) { throw 'Temporary directories left behind.' }
    Write-Output 'Windows ZIP and installer OK: both CLI pairs, exit codes 0/1/2, reinstall, damage, ownership, lock.'
} finally {
    $env:EMELA_OWL_INSTALL_DIR = $priorDir
    if ([IO.Directory]::Exists($root)) { [IO.Directory]::Delete($root, $true) }
}

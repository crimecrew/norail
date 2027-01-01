$taskTauriArgs = $args
$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path $PSScriptRoot -Parent
$taskLocalEnv = Join-Path $taskRoot 'out/toolchain/env.ps1'
if (Test-Path -LiteralPath $taskLocalEnv) {
    . $taskLocalEnv
} elseif (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
    $taskVsWhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $taskVsWhere) {
        $taskVsPath = & $taskVsWhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($taskVsPath) {
            & (Join-Path $taskVsPath 'Common7/Tools/Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
        }
    }
    if (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
        throw 'Install Visual Studio Build Tools: Desktop development with C++ and Windows 11 SDK, then retry.'
    }
}
& (Join-Path $taskRoot 'node_modules/.bin/tauri.cmd') @taskTauriArgs
exit $LASTEXITCODE

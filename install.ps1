# Builds Bhai and adds it to the Desktop and Start menu. No administrator rights needed.
$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
$cargo = if ($cargo) { $cargo.Source } else { "$env:USERPROFILE\.cargo\bin\cargo.exe" }
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\bhai-build" }
Push-Location $PSScriptRoot
try {
    & $cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally { Pop-Location }
$app = "$env:LOCALAPPDATA\Programs\Bhai"
New-Item -ItemType Directory -Force $app | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\release\bhai.exe", "$PSScriptRoot\assets\bhai.ico" $app -Force
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs')) {
    $link = $shell.CreateShortcut("$folder\Bhai.lnk")
    $link.TargetPath = "$app\bhai.exe"
    $link.IconLocation = "$app\bhai.ico"
    $link.WorkingDirectory = $app
    $link.WindowStyle = 7
    $link.Description = 'Bhai desktop assistant'
    $link.Save()
}
Write-Output 'Bhai is on your Desktop and in the Start menu.'

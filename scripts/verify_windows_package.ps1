param(
    [Parameter(Mandatory=$true)][string]$Version,
    [Parameter(Mandatory=$true)][string]$Exe,
    [Parameter(Mandatory=$true)][string]$Msi
)
$ErrorActionPreference = 'Stop'
$info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo((Resolve-Path -LiteralPath $Exe).Path)
if ($info.ProductVersion -ne $Version -or $info.FileVersion -ne $Version) {
    throw "EXE resource version differs from tag: $($info.ProductVersion) / $($info.FileVersion) / $Version"
}
$numeric = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart).$($info.FilePrivatePart)"
if ($numeric -ne "$Version.0") { throw "Wrong numeric EXE version: $numeric" }
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase((Resolve-Path -LiteralPath $Msi).Path, 0)
function Read-InstallerValue([string]$Query) {
    $view = $database.OpenView($Query)
    $view.Execute()
    $record = $view.Fetch()
    if ($null -eq $record) { return $null }
    return $record.StringData(1)
}
$msiVersion = Read-InstallerValue "SELECT ``Value`` FROM ``Property`` WHERE ``Property``='ProductVersion'"
if ($msiVersion -ne $Version) { throw "MSI version differs from tag: $msiVersion / $Version" }
$fileVersion = Read-InstallerValue "SELECT ``Version`` FROM ``File`` WHERE ``File``='AppExe'"
if ($fileVersion -ne "$Version.0") { throw "MSI payload version differs from tag: $fileVersion" }
$allUsers = Read-InstallerValue "SELECT ``Value`` FROM ``Property`` WHERE ``Property``='ALLUSERS'"
if ($allUsers -eq '1') { throw 'Installer must remain per-user' }
$upgradeCode = Read-InstallerValue "SELECT ``Value`` FROM ``Property`` WHERE ``Property``='UpgradeCode'"
if ($upgradeCode -ne '{D2F12A29-F618-4D78-B921-3970EDE006D8}') { throw 'UpgradeCode changed; existing installs would not upgrade' }
$cleanupCondition = Read-InstallerValue "SELECT ``Condition`` FROM ``InstallExecuteSequence`` WHERE ``Action``='CleanupStartup'"
if ($cleanupCondition -notmatch 'NOT UPGRADINGPRODUCTCODE' -or $cleanupCondition -notmatch 'REMOVE') { throw 'Startup cleanup must be limited to real uninstall' }
Write-Output "Verified EXE, MSI and embedded payload versions: $Version; per-user install and stable upgrade identity."

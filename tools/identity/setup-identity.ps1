<#
.SYNOPSIS
    NotchGlow istege bagli sparse MSIX kimlik paketini olusturur ve kaydeder/kaldirir (ADR 0007).
.PARAMETER Mode
    DevUnsigned: Imzasiz sparse MSIX uretir ve AllowUnsigned ile kaydeder (Gelistirici Modu acik olmali).
    SelfSigned: Yerel gecerli bir kendinden imzali kod imzalama sertifikasiyla .msix imzalar ve kaydeder.
    Unregister: Mevcut NotchGlow.Identity paket kaydini kaldirir.
.PARAMETER ExeDir
    notchglow.exe'nin bulundugu klasor. Varsayilan: target\release.
#>
[CmdletBinding()]
param(
    [ValidateSet('DevUnsigned', 'SelfSigned', 'Unregister')]
    [string]$Mode = 'SelfSigned',
    [string]$ExeDir = (Join-Path $PSScriptRoot '..\..\target\release')
)

$ErrorActionPreference = 'Stop'
$PackageName = 'NotchGlow.Identity'
$Publisher = 'CN=NotchGlow'
$MsixName = 'NotchGlow.Identity.msix'

if ($Mode -eq 'Unregister') {
    $pkgs = Get-AppxPackage -Name $PackageName -ErrorAction SilentlyContinue
    if (-not $pkgs) {
        Write-Host "Kayitli '$PackageName' paketi bulunamadi."
        exit 0
    }
    foreach ($p in $pkgs) {
        Remove-AppxPackage -Package $p.PackageFullName
        Write-Host "Kaldirildi: $($p.PackageFullName)"
    }
    exit 0
}

$ResolvedExeDir = (Resolve-Path -Path $ExeDir).Path
$ExePath = Join-Path $ResolvedExeDir 'notchglow.exe'
if (-not (Test-Path $ExePath)) {
    throw "notchglow.exe bulunamadi: $ExePath"
}

function Find-SdkTool([string]$Name) {
    $kitRoot = 'C:\Program Files (x86)\Windows Kits\10\bin'
    if (-not (Test-Path $kitRoot)) {
        throw "Windows SDK bulunamadi: $kitRoot"
    }
    $found = Get-ChildItem -Path $kitRoot -Recurse -Filter $Name -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -like '*\x64\*' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if (-not $found) {
        throw "$Name araci Windows SDK altinda bulunamadi."
    }
    return $found.FullName
}

function Write-SquarePng([string]$IcoPath, [string]$OutPath, [int]$Size) {
    Add-Type -AssemblyName System.Drawing
    $ico = New-Object System.Drawing.Icon($IcoPath, $Size, $Size)
    $bmp = New-Object System.Drawing.Bitmap($Size, $Size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.DrawIcon($ico, 0, 0)
    $g.Dispose()
    $ico.Dispose()
    $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

$MakeAppx = Find-SdkTool 'makeappx.exe'
$IcoPath = (Resolve-Path (Join-Path $PSScriptRoot '..\..\app\notchglow\icon\notchglow.ico')).Path
$ManifestSrc = (Resolve-Path (Join-Path $PSScriptRoot 'AppxManifest.xml')).Path

$Stage = Join-Path ([System.IO.Path]::GetTempPath()) ("ng-identity-" + [System.Guid]::NewGuid().ToString('N'))
$Assets = Join-Path $Stage 'Assets'
New-Item -ItemType Directory -Path $Assets -Force | Out-Null

try {
    Copy-Item -Path $ManifestSrc -Destination (Join-Path $Stage 'AppxManifest.xml') -Force
    Write-SquarePng -IcoPath $IcoPath -OutPath (Join-Path $Assets 'Square44x44Logo.png') -Size 44
    Write-SquarePng -IcoPath $IcoPath -OutPath (Join-Path $Assets 'Square150x150Logo.png') -Size 150
    Write-SquarePng -IcoPath $IcoPath -OutPath (Join-Path $Assets 'StoreLogo.png') -Size 50

    $OutMsix = Join-Path $ResolvedExeDir $MsixName
    if (Test-Path $OutMsix) {
        Remove-Item -Path $OutMsix -Force
    }
    & $MakeAppx pack /d $Stage /p $OutMsix /o
    if ($LASTEXITCODE -ne 0) {
        throw "makeappx basarisiz oldu (kod: $LASTEXITCODE)."
    }

    if ($Mode -eq 'SelfSigned') {
        $SignTool = Find-SdkTool 'signtool.exe'
        $cert = Get-ChildItem -Path Cert:\CurrentUser\My |
            Where-Object { $_.Subject -eq $Publisher -and $_.EnhancedKeyUsageList.ObjectId -contains '1.3.6.1.5.5.7.3.3' } |
            Sort-Object NotAfter -Descending |
            Select-Object -First 1
        if (-not $cert) {
            $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $Publisher -KeyUsage DigitalSignature -FriendlyName 'NotchGlow Local Identity' -CertStoreLocation 'Cert:\CurrentUser\My' -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
        }
        $inRoot = Get-ChildItem -Path Cert:\CurrentUser\Root | Where-Object { $_.Thumbprint -eq $cert.Thumbprint }
        if (-not $inRoot) {
            $tmpCer = Join-Path $Stage 'ng-identity.cer'
            Export-Certificate -Cert $cert -FilePath $tmpCer | Out-Null
            Import-Certificate -FilePath $tmpCer -CertStoreLocation 'Cert:\CurrentUser\Root' | Out-Null
        }
        & $SignTool sign /fd SHA256 /sha1 $cert.Thumbprint $OutMsix
        if ($LASTEXITCODE -ne 0) {
            throw "signtool basarisiz oldu (kod: $LASTEXITCODE)."
        }
        Add-AppxPackage -Path $OutMsix -ExternalLocation $ResolvedExeDir
    }
    else {
        Add-AppxPackage -Path $OutMsix -ExternalLocation $ResolvedExeDir -AllowUnsigned
    }

    Write-Host "Hazir ve kayitli: $OutMsix"
}
finally {
    if (Test-Path $Stage) {
        Remove-Item -Path $Stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}

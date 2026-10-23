<#
.SYNOPSIS
  Authenticode-signs one file; Tauri's bundle.windows.signCommand during a release build.
.DESCRIPTION
  Called by `tauri build` for the app exe and the NSIS installer (release workflow only;
  local and CI builds stay unsigned). Fails closed: until a signing vendor is chosen and
  its branch below is filled in, every call exits 1 and the release stops before anything
  is published. Add the vendor's tool here (cloud HSM / Artifact Signing), always with an
  RFC 3161 timestamp, and keep credentials in the protected `release` environment secrets.
  See docs/deployment-guide.md.
.EXAMPLE
  ./tools/sign-windows-file.ps1 -Path target/release/askanywhere.exe
#>
param(
  [Parameter(Mandatory, Position = 0)][string]$Path
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $Path)) {
  Write-Error "file to sign not found: $Path"
  exit 1
}

switch ($env:ASKANYWHERE_SIGNING_PROVIDER) {
  default {
    Write-Error ("Authenticode signing is not configured (ASKANYWHERE_SIGNING_PROVIDER " +
      "is '$env:ASKANYWHERE_SIGNING_PROVIDER'). Choose a vendor and add it to " +
      "tools/sign-windows-file.ps1 before publishing a release.")
    exit 1
  }
}

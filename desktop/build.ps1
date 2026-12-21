# Build MoonyDetectDesktop.exe (v1.3.0) with Windows built-in .NET Framework 4.8 csc.exe
param([string]$OutExe = 'MoonyDetectDesktop.exe')
$ErrorActionPreference = 'Stop'
$csc = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$wpf = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF'
$fx  = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319'
if (!(Test-Path $csc)) { throw "csc.exe not found at $csc" }
$sources = @('Models.cs','GeoIpDb.cs','JsonArchive.cs','FtpAndSdSync.cs','ModlessEngine.cs','ThemeAndDialogs.cs','MainWindow.cs','SelfTest.cs','Program.cs') | ForEach-Object { Join-Path $PSScriptRoot $_ }
$cscArgs = @('/nologo','/target:winexe','/platform:x64','/optimize+',"/out:$OutExe","/r:$wpf\PresentationCore.dll","/r:$wpf\PresentationFramework.dll","/r:$wpf\WindowsBase.dll","/r:$fx\System.Xaml.dll","/r:$fx\System.Web.Extensions.dll","/r:$fx\System.Core.dll","/r:$fx\System.dll") + $sources
& $csc @cscArgs
if ($LASTEXITCODE -ne 0) { throw "csc.exe failed with exit code $LASTEXITCODE" }
Write-Host "Built $OutExe successfully."

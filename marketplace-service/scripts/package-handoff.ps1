#requires -Version 7.0
[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$marketRoot=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$accountsRoot=(Resolve-Path -LiteralPath (Join-Path $marketRoot '../Regservis')).Path
$outputRoot=Join-Path $marketRoot 'handoff'
New-Item -ItemType Directory -Path $outputRoot -Force|Out-Null
$tempRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$stageRoot=Join-Path $tempRoot ('sportpj-package-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stageRoot|Out-Null
$tar=(Get-Command tar -ErrorAction Stop).Source
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Stage-File([string]$source,[string]$entry,[string]$stage){
    $target=[IO.Path]::GetFullPath((Join-Path $stage $entry))
    if(-not $target.StartsWith($stage+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid package entry'}
    $body=[IO.File]::ReadAllText($source)
    if($body -match '\d{8,}:[A-Za-z0-9_-]{30,}|BEGIN (RSA |EC )?PRIVATE KEY'){throw "Secret pattern in source: $entry"}
    New-Item -ItemType Directory -Path (Split-Path $target) -Force|Out-Null
    Copy-Item -LiteralPath $source -Destination $target
}
function Source-Files([string]$base,[string]$folder,[string]$stage){
    $allowed=@('.rs','.sql','.py','.ps1','.md','.json','.yaml','.toml','.conf','.example')
    foreach($file in Get-ChildItem -LiteralPath (Join-Path $base $folder) -Recurse -File -Force){
        $relative=[IO.Path]::GetRelativePath($base,$file.FullName)
        if($relative -match '(^|[\\/])(__pycache__|target|media|handoff)([\\/]|$)' -or $file.Name.StartsWith('.env') -or $file.Name.Contains('.backup-')){continue}
        if($file.Extension -notin $allowed){continue}
        Stage-File $file.FullName $relative $stage
    }
}
function Tar-Package([string]$stage,[string]$filename){
    $temporary=Join-Path $outputRoot ($filename+'.'+[Guid]::NewGuid().ToString('N')+'.tmp')
    & $tar -czf $temporary -C $stage .
    if($LASTEXITCODE -ne 0){throw "tar failed for $filename"}
    $entries=@(& $tar -tzf $temporary)
    if($LASTEXITCODE -ne 0 -or ($entries|Where-Object {$_ -match '(^|/)\.env($|\.(?!example$))|(^|/)(target|media|handoff|__pycache__)/'})){throw 'Unexpected file in deployment archive'}
    Move-Item -LiteralPath $temporary -Destination (Join-Path $outputRoot $filename) -Force
}
try {
    $marketStage=Join-Path $stageRoot 'marketplace'
    New-Item -ItemType Directory -Path $marketStage|Out-Null
    foreach($file in @('Cargo.toml','Cargo.lock','Dockerfile','.dockerignore','.gitignore','.env.example','README.md','FRONTEND.md')){Stage-File (Join-Path $marketRoot $file) $file $marketStage}
    foreach($folder in @('.cargo','src','migrations','tests','scripts','infrastructure','docs','contracts','postman')){Source-Files $marketRoot $folder $marketStage}
    Tar-Package $marketStage 'marketplace-deploy.tar.gz'

    $accountStage=Join-Path $stageRoot 'accounts'
    New-Item -ItemType Directory -Path $accountStage|Out-Null
    foreach($file in @('Cargo.toml','Cargo.lock','.dockerignore','.env.example','infrastructure/compose.yaml','services/accounts-service/Cargo.toml','services/accounts-service/Dockerfile','services/accounts-service/.dockerignore','services/accounts-service/README.md')){Stage-File (Join-Path $accountsRoot $file) $file $accountStage}
    foreach($folder in @('services/accounts-service/src','services/accounts-service/migrations','services/accounts-service/tests')){Source-Files $accountsRoot $folder $accountStage}
    Tar-Package $accountStage 'accounts-v2-update.tar.gz'

    $frontend=@(@('FRONTEND.md','README.md'),@('contracts/accounts-v2.openapi.json','contracts/accounts-v2.openapi.json'),@('contracts/marketplace.openapi.json','contracts/marketplace.openapi.json'),@('postman/Smart-Strength-Marketplace.postman_collection.json','postman/Smart-Strength-Marketplace.postman_collection.json'),@('postman/Smart-Strength-Marketplace-Local.postman_environment.json','postman/Smart-Strength-Marketplace-Local.postman_environment.json'),@('docs/marketplace-frontend-design.md','docs/marketplace-frontend-design.md'),@('docs/marketplace-postman.md','docs/marketplace-postman.md'),@('docs/marketplace-architecture.md','docs/marketplace-architecture.md'))
    $temporary=Join-Path $outputRoot ('frontend-'+[Guid]::NewGuid().ToString('N')+'.tmp')
    $zip=[IO.Compression.ZipFile]::Open($temporary,[IO.Compression.ZipArchiveMode]::Create)
    try {foreach($pair in $frontend){[IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $marketStage $pair[0]),$pair[1])|Out-Null}}finally{$zip.Dispose()}
    Move-Item -LiteralPath $temporary -Destination (Join-Path $outputRoot 'Smart-Strength-Marketplace-Frontend.zip') -Force
    Get-ChildItem -LiteralPath $outputRoot -File|Where-Object {$_.Name -match '\.(zip|tar\.gz)$'}|Select-Object Name,Length
    'PASS: deployment archives and frontend ZIP generated from explicit source allowlists; no production .env, video or target included.'
} finally {
    $resolved=[IO.Path]::GetFullPath($stageRoot)
    if($resolved.StartsWith($tempRoot.TrimEnd([IO.Path]::DirectorySeparatorChar)+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase) -and [IO.Path]::GetFileName($resolved).StartsWith('sportpj-package-')){Remove-Item -LiteralPath $resolved -Recurse -Force}
}

# Test-only smoke run. Always uses the sample dummy environment and an isolated project.
[CmdletBinding()]
param([switch]$SkipBuild)
$ErrorActionPreference='Stop'
$taskRoot=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location -LiteralPath $taskRoot
$compose=@('compose','-p','sportpj-marketplace-e2e','--env-file','.env.example','-f','infrastructure/compose.dev.yaml','-f','tests/compose.smoke.yaml')
if($SkipBuild){ & docker @compose up -d --no-build } else { & docker @compose up -d --build }
if($LASTEXITCODE -ne 0){throw 'Compose startup failed'}
$ready=$false
for($attempt=0;$attempt -lt 40;$attempt++){
    try { $h=Invoke-RestMethod 'http://localhost:58082/api/v1/marketplace/health/ready';if($h.status -eq 'ready'){$ready=$true;break} } catch { }
    Start-Sleep -Seconds 1
}
if(-not $ready){throw 'Services did not become ready'}
function Hmac([byte[]]$key,[string]$data){
    $h=[Security.Cryptography.HMACSHA256]::new($key)
    try { return ,$h.ComputeHash([Text.Encoding]::UTF8.GetBytes($data)) } finally { $h.Dispose() }
}
function Login([long]$telegramId){
    $user=@{id=$telegramId;first_name='Test author'}|ConvertTo-Json -Compress
    $stamp=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $secret=Hmac ([Text.Encoding]::UTF8.GetBytes('WebAppData')) 'replace-with-bot-token'
    $signature=Hmac $secret "auth_date=$stamp`nuser=$user"
    $hash=[BitConverter]::ToString($signature).Replace('-','').ToLowerInvariant()
    $initData="auth_date=$stamp&user=$([Uri]::EscapeDataString($user))&hash=$hash"
    Invoke-RestMethod -Method Post 'http://localhost:58081/api/v2/auth/telegram' -ContentType 'application/json' -Body (@{initData=$initData}|ConvertTo-Json -Compress)
}
function Api([string]$method,[string]$path,$data,$headers){
    $requestArgs=@{Method=$method;Uri="http://localhost:58082/api/v1/marketplace$path";Headers=$headers}
    if($null -ne $data){$requestArgs.ContentType='application/json';$requestArgs.Body=$data|ConvertTo-Json -Compress}
    Invoke-RestMethod @requestArgs
}
$testActor=800000000+[int](Get-Random -Maximum 100000000)
$author=Login $testActor
$headers=@{Authorization="Bearer $($author.accessToken)"}
$creator=Invoke-RestMethod -Method Put 'http://localhost:58081/api/v2/users/me/creator-profile' -Headers $headers -ContentType 'application/json' -Body '{"headline":"Test trainer","bio":"Local integration smoke"}'
if($creator.userId -ne $author.user.id){throw 'Creator identity mismatch'}
$course=Api POST '/creator/courses' @{title='Local smoke course';description='Synthetic test only';category='strength';level='beginner';priceXtr=100;coverUrl=$null} $headers
$free=Api POST "/creator/courses/$($course.id)/lessons" @{title='Preview';position=1;isPreview=$true} $headers
$paid=Api POST "/creator/courses/$($course.id)/lessons" @{title='Paid';position=2;isPreview=$false} $headers
$sample=Join-Path ([IO.Path]::GetTempPath()) ('sportpj-smoke-'+[Guid]::NewGuid().ToString('N')+'.mp4')
try {
    & docker @compose exec -T marketplace-service ffmpeg -y -v error -f lavfi -i 'color=c=black:s=160x90:d=1' -c:v libx264 -pix_fmt yuv420p -movflags +faststart /tmp/marketplace-smoke.mp4
    if($LASTEXITCODE -ne 0){throw 'Sample video generation failed'}
    & docker @compose cp 'marketplace-service:/tmp/marketplace-smoke.mp4' $sample
    if($LASTEXITCODE -ne 0){throw 'Sample video copy failed'}
    foreach($lesson in @($free,$paid)){
        $uploaded=Invoke-RestMethod -Method Put -Uri "http://localhost:58082/api/v1/marketplace/creator/lessons/$($lesson.id)/video" -Headers $headers -ContentType 'video/mp4' -InFile $sample
        if(-not $uploaded.videoReady){throw 'Video was not validated'}
    }
    $published=Api POST "/creator/courses/$($course.id)/publish" $null $headers
    if($published.status -ne 'published'){throw 'Publication failed'}
    $public=Api GET "/courses/$($course.id)" $null @{}
    if($public.lessons[1].canWatch){throw 'Paid lesson leaked to anonymous visitor'}
    $playback=Api POST "/lessons/$($free.id)/playback" $null @{}
    $range=Invoke-WebRequest -Uri $playback.url -Headers @{Range='bytes=0-31'}
    if($range.StatusCode -ne 206){throw 'Range streaming failed'}
    $buyer=Login ($testActor+1)
    $buyerHeaders=@{Authorization="Bearer $($buyer.accessToken)"}
    $denied=$false
    try { Api POST "/lessons/$($paid.id)/playback" $null $buyerHeaders | Out-Null } catch { if([int]$_.Exception.Response.StatusCode -eq 403){$denied=$true}else{throw} }
    if(-not $denied){throw 'Unpaid buyer accessed paid video'}
    Write-Output 'PASS: real Accounts V2 login + introspection, creator profile, course/lessons, ffmpeg MP4 upload + ffprobe, publication, anonymous preview, Range 206, denied unpaid buyer.'
    Write-Output 'No real Telegram invoices or money transfers were made. Payment callbacks are covered separately by isolated tests with a mock Telegram port.'
} finally {
    if(Test-Path -LiteralPath $sample){Remove-Item -LiteralPath $sample -Force}
}

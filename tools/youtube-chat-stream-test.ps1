# How long does YouTube keep a live chat streaming call (liveChatMessages.streamList) open?
#
# Clutch's chat reader sees YouTube close each call after about 10 seconds, and every call costs
# 5 units of the shared daily quota. This opens the same call over HTTP/1.1 and over HTTP/2 and
# logs when data arrives and when the connection ends, to see whether the protocol (or anything
# else) decides how long it stays open.
#
# Run it while you are live on YouTube (pwsh 7):
#   1. Get a token: https://developers.google.com/oauthplayground → scope
#      https://www.googleapis.com/auth/youtube.readonly → Authorize → Exchange → copy the
#      access token. The calls then count against the Playground's quota, not Clutch's.
#   2. pwsh -File tools\youtube-chat-stream-test.ps1 -Token <access token>
#
# Each run opens up to -Calls connections per protocol and stops after -Minutes per protocol.

param(
    [Parameter(Mandatory)] [string] $Token,
    [string] $ChatId,
    [int] $Calls = 6,
    [int] $Minutes = 3
)

$ErrorActionPreference = 'Stop'
$api = 'https://youtube.googleapis.com/youtube/v3'  # the host Clutch uses

function New-Client([version] $version) {
    $handler = [System.Net.Http.SocketsHttpHandler]::new()
    $client = [System.Net.Http.HttpClient]::new($handler)
    $client.Timeout = [System.Threading.Timeout]::InfiniteTimeSpan
    $client.DefaultRequestVersion = $version
    $client.DefaultVersionPolicy = [System.Net.Http.HttpVersionPolicy]::RequestVersionExact
    $client.DefaultRequestHeaders.Authorization =
        [System.Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $Token)
    $client
}

if (-not $ChatId) {
    $client = New-Client ([version] '1.1')
    $response = $client.GetAsync(
        "$api/liveBroadcasts?part=snippet&broadcastStatus=active&broadcastType=all").Result
    $body = $response.Content.ReadAsStringAsync().Result
    if (-not $response.IsSuccessStatusCode) {
        throw "Finding the live broadcast failed ($([int] $response.StatusCode)): $body"
    }
    $reply = $body | ConvertFrom-Json
    $live = $reply.items | Where-Object { $_.snippet.liveChatId } | Select-Object -First 1
    if (-not $live) { throw 'No live broadcast with a chat on this account. Go live first.' }
    $ChatId = $live.snippet.liveChatId
    Write-Host "Live: $($live.snippet.title)  chat $ChatId"
}

foreach ($version in @([version] '1.1', [version] '2.0')) {
    Write-Host "`n=== HTTP/$version ==="
    $client = New-Client $version
    $page = $null
    $deadline = (Get-Date).AddMinutes($Minutes)
    for ($call = 1; $call -le $Calls -and (Get-Date) -lt $deadline; $call++) {
        $url = "$api/liveChat/messages/stream?liveChatId=$ChatId&part=snippet&maxResults=200"
        if ($page) { $url += "&pageToken=$page" }
        $request = [System.Net.Http.HttpRequestMessage]::new('GET', $url)
        $request.Version = $version
        $request.VersionPolicy = [System.Net.Http.HttpVersionPolicy]::RequestVersionExact
        $started = Get-Date
        try {
            $response = $client.SendAsync($request,
                [System.Net.Http.HttpCompletionOption]::ResponseHeadersRead).Result
        } catch {
            Write-Host "call $call failed to start: $($_.Exception.InnerException.Message)"
            break
        }
        Write-Host ("call {0}: status {1}, HTTP/{2}" -f $call, [int] $response.StatusCode, $response.Version)
        if (-not $response.IsSuccessStatusCode) {
            Write-Host $response.Content.ReadAsStringAsync().Result
            break
        }
        $stream = $response.Content.ReadAsStreamAsync().Result
        $buffer = [byte[]]::new(8192)
        $bytes = 0
        $chunks = 0
        $text = ''
        try {
            while (($n = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                $bytes += $n
                $chunks++
                $text += [System.Text.Encoding]::UTF8.GetString($buffer, 0, $n)
                Write-Host ("  +{0,6:N1} s  {1} bytes" -f ((Get-Date) - $started).TotalSeconds, $n)
            }
            $how = 'closed by YouTube'
        } catch {
            $how = "broke: $($_.Exception.Message)"
        }
        $open = ((Get-Date) - $started).TotalSeconds
        Write-Host ("  open {0:N1} s, {1} chunks, {2} bytes, {3}" -f $open, $chunks, $bytes, $how)
        $tokens = [regex]::Matches($text, '"nextPageToken"\s*:\s*"([^"]+)"')
        if ($tokens.Count -gt 0) { $page = $tokens[$tokens.Count - 1].Groups[1].Value }
        $response.Dispose()
    }
    $client.Dispose()
}
Write-Host "`nIf HTTP/2 calls stay open much longer than HTTP/1.1, Clutch's chat reader should use HTTP/2.`n(2026-12-14: both closed after about 10.5 s.)"

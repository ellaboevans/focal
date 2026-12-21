$out = "$env:TEMP\onlooker-measure.txt"
$top = "$env:TEMP\onlooker-top.txt"
$spike = "$PSScriptRoot\target\release\onlooker-guard-windows.exe"
Add-Type -Namespace W -Name P -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f);'
# ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED: no sleep, screen on, both phases alike.
[W.P]::SetThreadExecutionState([uint32]"0x80000003") | Out-Null
$inv = [Globalization.CultureInfo]::InvariantCulture
"phase,t,discharge_mW,remaining_mWh,total_cpu_pct,spike_cpu_s,spike_ws_MB,online" | Out-File $out -Encoding ascii
"" | Out-File $top -Encoding ascii
function Battery { Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus | Select-Object -First 1 }
function CpuTimes { $h = @{}; Get-Process | ForEach-Object { try { $h["$($_.Name)#$($_.Id)"] = $_.TotalProcessorTime.TotalSeconds } catch {} }; $h }
function Phase($name, $seconds, $proc) {
  $before = CpuTimes
  $t0 = Get-Date
  while (((Get-Date) - $t0).TotalSeconds -lt $seconds) {
    $cpu = (Get-Counter "\Processor(_Total)\% Processor Time" -SampleInterval 10 -MaxSamples 1).CounterSamples[0].CookedValue
    $b = Battery
    $sc = ""; $ws = ""
    if ($proc) { $proc.Refresh(); if (-not $proc.HasExited) { $sc = $proc.TotalProcessorTime.TotalSeconds.ToString($inv); $ws = [math]::Round($proc.WorkingSet64 / 1MB, 1).ToString($inv) } }
    [string]::Format($inv, "{0},{1:F0},{2},{3},{4:F2},{5},{6},{7}", $name, ((Get-Date) - $t0).TotalSeconds, $b.DischargeRate, $b.RemainingCapacity, $cpu, $sc, $ws, $b.PowerOnline) | Out-File $out -Append -Encoding ascii
  }
  $after = CpuTimes
  $span = ((Get-Date) - $t0).TotalSeconds
  "== $name ($([math]::Round($span)) s): CPU seconds used, top 12" | Out-File $top -Append -Encoding ascii
  $after.Keys | ForEach-Object { [pscustomobject]@{ P = $_; S = $after[$_] - ($(if ($before.ContainsKey($_)) { $before[$_] } else { 0 })) } } |
    Sort-Object S -Descending | Select-Object -First 12 |
    ForEach-Object { [string]::Format($inv, "{0,8:F1} s  {1,6:F2}% of a core  {2}", $_.S, 100 * $_.S / $span, $_.P) } | Out-File $top -Append -Encoding ascii
}
Phase "baseline" 600 $null
$p = Start-Process -FilePath $spike -ArgumentList "watch","--seconds","610","--fps","3","--width","640","--quiet" -RedirectStandardOutput "$env:TEMP\onlooker-watch.txt" -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 5
Phase "camera" 600 $p
$p.WaitForExit(30000) | Out-Null
[W.P]::SetThreadExecutionState([uint32]"0x80000000") | Out-Null
"done" | Out-File $out -Append -Encoding ascii

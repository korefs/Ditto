# gasto por linha de execucao enquanto o anel aparece
$env:DITADO_MIC="$PSScriptRoot\quiet.wav"; $env:DITADOS_DIR="$PSScriptRoot\out\chip"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru -RedirectStandardError "$PSScriptRoot\out\chip\error.txt"
try { Start-Sleep 4; $p.Refresh(); $a=@{}; foreach($t in $p.Threads){ $a[$t.Id]=$t.TotalProcessorTime.TotalMilliseconds }
 Start-Sleep 5; $p.Refresh(); foreach($t in $p.Threads){ $d=($t.TotalProcessorTime.TotalMilliseconds-$a[$t.Id])/50; if($d -gt 1){ "$($t.Id) $([math]::Round($d))% kernel=$([math]::Round($t.PrivilegedProcessorTime.TotalMilliseconds)) inicio=$($t.StartTime.ToString('ss.fff'))" } } }
finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Remove-Item "$PSScriptRoot\out\chip\*.wav" -ErrorAction SilentlyContinue }

# start.ps1 <nome> : quanto depois do Alt (1500 ms) a gravacao comeca, com o que houver em styles\<nome>\models
param($nome)
. "$PSScriptRoot\window.ps1" none
$d="$PSScriptRoot\out\styles\$nome"; New-Item -ItemType Directory -Force $d | Out-Null; Remove-Item "$d\*.wav","$d\*.md" -EA 0; '{"lingua": "pt"}' | Set-Content "$d\app.ron" -NoNewline
$env:DITADOS_DIR=$d; $env:DITADO_ROTEIRO='1500:alt=1;3500:alt=0'
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru
try { $s=''; foreach($i in 1..9){ Wait 500; $p.Refresh(); $s+=" $([math]::Round($p.TotalProcessorTime.TotalSeconds,1))/$([math]::Round($p.WorkingSet64/1MB))" }; $w=Get-ChildItem "$d\*.wav" | Select -First 1
 "$nome`: gravacao comecou $([int]($w.CreationTime-$p.StartTime).TotalMilliseconds) ms depois de abrir, durou $([math]::Round($w.Length/32000,1)) s; cpu/memoria a cada 0,5 s:$s" } finally { Stop-Process -Id $p.Id -EA 0 }

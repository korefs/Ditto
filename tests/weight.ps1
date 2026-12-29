# quanto do processador o alto da tela gasta: weight.ps1 <json> ; sem falar nada, para nao medir a transcricao. A janela aparece por uns segundos
param($nome,$ron,$exe="$PSScriptRoot\app\Ditto.exe")
. "$PSScriptRoot\window.ps1" none
$env:DITADO_MIC="$PSScriptRoot\quiet.wav"; $env:DITADOS_DIR="$PSScriptRoot\out\styles\weight-$nome"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $ron | Set-Content "$env:DITADOS_DIR\app.ron" -NoNewline
$env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'
$p=Start-Process $exe -PassThru
try { Wait 3500; $p.Refresh(); $a=$p.TotalProcessorTime.TotalSeconds; Wait 5000; $p.Refresh(); "$nome`: $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$a)/5*100))% de um nucleo, $([math]::Round($p.WorkingSet64/1MB)) MB" } finally { Stop-Process -Id $p.Id -EA 0 }

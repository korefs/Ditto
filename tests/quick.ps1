# defaults.ps1 <nome> <app.ron> : com estas escolhas guardadas, o texto aparece no alto e so e digitado ao soltar?
param($nome,$ron,$volta=8120)
. "$PSScriptRoot\window.ps1" none
$d="$PSScriptRoot\out\styles\defaults-$nome"; New-Item -ItemType Directory -Force $d | Out-Null; Remove-Item "$d\typed.txt","$d\app.ron" -EA 0; if($ron){ $ron | Set-Content "$d\app.ron" -NoNewline }
$env:DITADOS_DIR=$d; $env:DITADO_PAPEL="$d\typed.txt"; $env:DITADO_DIGITAR='1'; $env:DITADO_ROTEIRO="3000:alt=1;8000:alt=0;$volta`:alt=1;11500:alt=0"
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru
try { Wait 3000; Shot ([W]::Find($p.Id,'Ditto, anel')) "styles\defaults-$nome-a"; Wait 3800; Shot ([W]::Find($p.Id,'Ditto, anel')) "styles\defaults-$nome"; $antes=Test-Path "$d\typed.txt"; Wait 7500
 $t=if(Test-Path "$d\typed.txt"){ (-join (Get-Content "$d\typed.txt" -Encoding utf8 | % { $_.Split('|',3)[2] })).Length }else{0}; "$nome`: digitou falando: $antes; letras depois de soltar: $t" } finally { Stop-Process -Id $p.Id -EA 0 }

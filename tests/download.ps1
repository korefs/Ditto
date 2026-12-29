# download.ps1 <nome> <porta do server.py> <roteiro a partir de 3500 ms> <momentos,...> : baixa um modelo pela tela, sem internet
param($nome,$porta,$plano,[string]$em)
$env:DITADO_BAIXAR="http://127.0.0.1:$porta"; $d="$PSScriptRoot\out\styles\$nome"; if(Test-Path "$d\models"){ Remove-Item "$d\models" -Recurse }
& "$PSScriptRoot\screen.ps1" $nome '{}' "1500:tecla=Ctrl+Comma;2300:move=600,400;2350:roda=-560;$plano" ([int[]]($em -split '_')) | Select-Object -First 1
Select-String "$d\app.ron" -Pattern '"corretor"' | % { $_.Line.Trim() }; Get-ChildItem "$d\models" -EA 0 | % { "$($_.Name) $($_.Length)" }

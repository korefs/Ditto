# fotografa a janela do anel fora da tela: styles.ps1 <nome da foto> <app.ron em json> [escuro|claro: paisagem de mentira atras do vidro] [momentos em ms]
param($nome,$ron,$fundo,[int[]]$em=@(2500,4200,7000,9300))
. "$PSScriptRoot\window.ps1" none
$env:DITADOS_DIR="$PSScriptRoot\out\styles\$nome"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $ron | Set-Content "$env:DITADOS_DIR\app.ron" -NoNewline
$env:DITADO_ROTEIRO='1500:gravar'; if($fundo){ $env:DITADO_FUNDO=$fundo }
$all=New-Object Drawing.Bitmap (720*2),(250*[int][Math]::Ceiling($em.Count/2)); $g=[Drawing.Graphics]::FromImage($all)
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $n=0
try { foreach($s in $em){ Wait ([Math]::Max(1,$s-$t.ElapsedMilliseconds)); $h=[W]::Find($p.Id,'Ditto, anel'); $b=New-Object Drawing.Bitmap 720,250; $c=[Drawing.Graphics]::FromImage($b); $dc=$c.GetHdc(); [void][W]::PrintWindow($h,$dc,2); $c.ReleaseHdc($dc)
  $x=($n%2)*720; $y=[int][Math]::Floor($n/2)*250; $cor=if($fundo -eq 'claro' -or ($n%2 -and -not $fundo)){[Drawing.Color]::White}elseif($fundo){[Drawing.Color]::SlateGray}else{[Drawing.Color]::FromArgb(28,30,36)}
  $g.FillRectangle((New-Object Drawing.SolidBrush $cor),$x,$y,720,250); $g.DrawImage($b,$x,$y); $n++ } } finally { Stop-Process -Id $p.Id -EA 0 }
$all.Save("$PSScriptRoot\out\styles\$nome.png"); "$nome`: $n fotos"

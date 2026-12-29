# 6 partidas seguidas: o anel aparece sempre, na hora, e volta para cima se outra janela "no topo" o cobrir
. { $s=Get-Content "$PSScriptRoot\above.ps1" -Raw; Invoke-Expression ($s.Substring(0,$s.IndexOf('$env:DITADOS_DIR'))) }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Windows.Forms,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Cover : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
$env:DITADOS_DIR="$PSScriptRoot\out\chip"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'; $mid=[Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2
foreach($n in 1..3){ $p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $first=0; $bg=$null; $hid=0; $back=0
 try { while($t.ElapsedMilliseconds -lt 5500){ [Windows.Forms.Application]::DoEvents(); $o=[A]::Over($p.Id); $ms=$t.ElapsedMilliseconds
   if(!$first -and $ms -gt 1000 -and $o -like 'na tela*'){ $first=$ms }
   if($first -and !$bg -and $ms -gt $first+800){ $bg=New-Object Cover -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;Bounds=(New-Object Drawing.Rectangle ([int]($mid-100)),0,200,150)}; $bg.Show(); $at=$ms }
   if($bg -and $o -match 'WindowsForms'){ $hid=1; $o1=$o } elseif($hid -and !$back){ $back=$ms-$at }
   Start-Sleep -Milliseconds 15 }
   $p.Refresh(); "partida $n`: anel aos $first ms; coberto $hid, voltou em $back ms; no fim: $o; processador $([math]::Round($p.TotalProcessorTime.TotalSeconds,1)) s" }
 finally { if($bg){"  janela de teste: $($bg.Bounds) visivel $($bg.Visible)"; $bg.Close()}; Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 300; Remove-Item "$PSScriptRoot\out\chip\*.wav" -ErrorAction SilentlyContinue } }

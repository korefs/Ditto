# a sombra e o preto em cima de uma tela branca de verdade: poe um fundo branco do teste no alto da tela por uns segundos e fotografa
. "$PSScriptRoot\window.ps1" none
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Bg : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
$w=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $all=New-Object Drawing.Bitmap 760,780; $ga=[Drawing.Graphics]::FromImage($all); $y=0
foreach($c in @(@('fitas','sombra','true'),@('fitas','sombra','false'),@('aurora','preto','true'))){
 $dir="$PSScriptRoot\out\styles\white"; New-Item -ItemType Directory -Force $dir | Out-Null; "{`"anel`": `"$($c[0])`", `"texto-no-anel`": `"true`", `"fundo`": `"$($c[1])`", `"texto-por-cima`": `"$($c[2])`"}" | Set-Content "$dir\app.ron" -NoNewline
 $env:DITADOS_DIR=$dir; $env:DITADO_ROTEIRO='1000:gravar'; $env:DITADO_CHIP='1'
 $bg=New-Object Bg -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;BackColor=[Drawing.Color]::White;Bounds=(New-Object Drawing.Rectangle ([int]($w.Width/2-380)),0,760,260)}
 $p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru
 try { Wait 5200; $bg.Show(); $h=[W]::Find($p.Id,'Ditto, anel'); [void][W]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13); $bg.Refresh(); Wait 900; $ga.CopyFromScreen($bg.Left,0,0,$y,(New-Object Drawing.Size 760,260)) } finally { $bg.Close(); Stop-Process -Id $p.Id -EA 0 }
 $y+=260 }
$all.Save("$PSScriptRoot\out\styles\white.png"); 'fotografado'

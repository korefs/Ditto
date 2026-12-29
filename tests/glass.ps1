# o retrato de verdade: poe um fundo do teste no alto da tela por uns segundos e confere que o vidro ve esse fundo, e nao a si mesmo
. "$PSScriptRoot\window.ps1" none
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Bg : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
Add-Type 'using System; using System.Runtime.InteropServices; public class Af { [DllImport("user32.dll")] public static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a); }'
$dir="$PSScriptRoot\out\styles\real"; New-Item -ItemType Directory -Force $dir | Out-Null; '{"anel": "fitas", "texto-no-anel": "true", "vidro": "true"}' | Set-Content "$dir\app.ron" -NoNewline
$env:DITADOS_DIR=$dir; $env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'; $env:DITADO_RETRATO="$dir\capture.bin"; Remove-Item $env:DITADO_RETRATO -EA 0
$w=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $bmp=New-Object Drawing.Bitmap 760,260; $g=[Drawing.Graphics]::FromImage($bmp)
foreach($i in 0..18){ foreach($j in 0..6){ $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(40+$i*11,30+$j*30,200-$i*9))),$i*40,$j*40,40,40) } }
$bg=New-Object Bg -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;BackgroundImage=$bmp;Bounds=(New-Object Drawing.Rectangle ([int]($w.Width/2-380)),0,760,260)}
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru
try { Wait 3500; $bg.Show(); $h=[W]::Find($p.Id,'Ditto, anel'); $bg.TopMost=$false; $bg.TopMost=$true; [void][W]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13); $bg.Refresh(); Wait 1200
 $a=0; [void][Af]::GetWindowDisplayAffinity($h,[ref]$a); "fora das fotos da tela: $($a -eq 0x11)"; $r=New-Object W+R; [void][W]::GetWindowRect($h,[ref]$r)
 Copy-Item $env:DITADO_RETRATO "$dir\one.bin"; $d=[IO.File]::ReadAllBytes("$dir\one.bin"); $sw=[BitConverter]::ToInt32($d,0); $sh=[BitConverter]::ToInt32($d,4); $bad=0; $n=0
 for($y=3;$y -lt $sh;$y+=6){ for($x=3;$x -lt $sw;$x+=6){ $o=8+($y*$sw+$x)*4; $c=$bmp.GetPixel($x+$r.L-$bg.Left,$y); $n++; if([Math]::Abs($d[$o]-$c.B)+[Math]::Abs($d[$o+1]-$c.G)+[Math]::Abs($d[$o+2]-$c.R) -gt 6){ $bad++ } } }
 "retrato ${sw}x${sh}: $bad de $n pontos diferentes do fundo"
 $p.Refresh(); $c0=$p.TotalProcessorTime.TotalSeconds; Wait 2500; $p.Refresh(); "processador com o vidro: $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$c0)/2.5*100))% de um nucleo" }
finally { $bg.Close(); Stop-Process -Id $p.Id -EA 0; Remove-Item "$dir\*.bin" -EA 0 }

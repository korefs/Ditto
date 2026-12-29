# Testa o programa inteiro fora da tela: ditto.ps1 config | dictation <pid do programa de teste que toca som>
param($o,$alvo)
# em below e frame, $alvo escolhe a animacao: nada, luz ou pontilhado
$jeito=if($alvo -eq 'luz'){', "anel": "luz"'}elseif($alvo -eq 'pontilhado'){', "anel": "luz", "luz-aparencia": "pontilhado", "luz-cores": "oceano"'}else{''}
$parte='none'; . "$PSScriptRoot\window.ps1" none
Add-Type 'using System; using System.Runtime.InteropServices; public class T { [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,int a,out int v,int n); public static bool Cloaked(IntPtr h){ int v; DwmGetWindowAttribute(h,14,out v,4); return v!=0; } public static int Last; [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int p); public static IntPtr Own(int pid){ IntPtr h=IntPtr.Zero; while((h=FindWindowEx(IntPtr.Zero,h,"DittoBandeja",null))!=IntPtr.Zero){ int q; GetWindowThreadProcessId(h,out q); if(q==pid) return h; } return h; } }'
function Open($dir,$plan){ $env:DITADOS_DIR="$PSScriptRoot\out\$dir"; $env:DITADO_ROTEIRO=$plan; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru }
function Login(){ $v=(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').DittoTeste; if($v){"sim: $v"}else{'nao'} }
if($o -eq 'config'){
 $ron="$PSScriptRoot\out\config\app.ron"; if(Test-Path $ron){ Remove-Item $ron }
 $p=Open 'config' '1500:tecla=Ctrl+Comma;2000:602,205;2300:move=600,400;2350:roda=-3000;3700:919,450;4700:919,450;5700:919,630;6700:880,285'
 $t=[Diagnostics.Stopwatch]::StartNew(); $h=0
 try { foreach($s in 4300,5300,6300,7300){ Wait ([Math]::Max(1,$s-$t.ElapsedMilliseconds)); $h=[W]::Find($p.Id,'Ditto'); Shot $h "k-$s"; "$s ms: abre com o Windows: $(Login)" }
   [void][W]::PostMessage([T]::Own($p.Id),0x111,[IntPtr]3,[IntPtr]::Zero); "fechou: $($p.WaitForExit(5000))"; Select-String -Path $ron -Pattern '"(anel|sons|volume-dos-sons|durante|abaixar-para|abrir-ouvindo)"' | ForEach-Object { $_.Line.Trim() } }
 finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' DittoTeste -ErrorAction SilentlyContinue }
 # abre de novo, em pausa, minimizado, e segura o Alt: nada pode gravar
 (Get-Content $ron -Raw) -replace '"abrir-ouvindo": "true"','"abrir-ouvindo": "false"' | Set-Content $ron -NoNewline
 $env:DITADO_SONS="$PSScriptRoot\out\config\sounds.txt"; if(Test-Path $env:DITADO_SONS){ Remove-Item $env:DITADO_SONS }
 $p=Open 'config' '1500:alt=1;3000:alt=0;3300:tecla=Ctrl+Comma'
 try { Wait 4500; Shot ([W]::Find($p.Id,'Ditto')) 'k-paused'; "em pausa, segurar o Alt gravou: $(Test-Path $env:DITADO_SONS)" } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 $env:DITADO_ROTEIRO=''; $p=Start-Process "$PSScriptRoot\app\Ditto.exe" -ArgumentList '--minimizado' -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $was=''
 try { while($t.ElapsedMilliseconds -lt 3500){ $h=[W]::Find($p.Id,'Ditto'); $is="janela $($h -ne 0), minimizada $([W]::IsIconic($h)), a vista $([W]::IsWindowVisible($h) -and -not [W]::IsIconic($h))"; if($is -ne $was){ $was=$is; "com --minimizado, $($t.ElapsedMilliseconds) ms: $is" }; Start-Sleep -Milliseconds 10 } } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}
if($o -eq 'dictation'){
 $env:DITADO_ALVO="$alvo"; $env:DITADO_SONS="$PSScriptRoot\out\dictation\sounds.txt"; if(Test-Path $env:DITADO_SONS){ Remove-Item $env:DITADO_SONS }
 $p=Open 'dictation' '2000:alt=1;6000:alt=0;9000:alt=1;9200:alt=0'
 try { Wait 10500; "sons:"; Get-Content $env:DITADO_SONS } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}
if($o -eq 'light'){
 $p=Open 'config' '1500:160,664;2000:tecla=Ctrl+Comma;2300:move=600,400'
 try { Wait 3300; Shot ([W]::Find($p.Id,'Ditto')) 'k-light' } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}
if($o -eq 'tray'){
 function See($h,$what){ $r=New-Object W+R; [void][W]::GetWindowRect($h,[ref]$r); "${what}: a vista $([W]::IsWindowVisible($h)), minimizada $([W]::IsIconic($h)), $($r.Rt-$r.L)x$($r.B-$r.T) em $($r.L),$($r.T)" }
 $z=[IntPtr]::Zero; $ron="$PSScriptRoot\out\tray\app.ron"
 New-Item -ItemType Directory -Force "$PSScriptRoot\out\tray" | Out-Null
 $trayOn='{"bandeja":"true","bandeja-dev-1":"true"}'
 $trayOn | Set-Content -LiteralPath $ron -NoNewline
 $p=Open 'tray' '1500:986,27'
 try { Wait 1300; $h=[W]::Find($p.Id,'Ditto'); See $h 'aberta'; Wait 1200; See $h 'botao de minimizar'; $w=[T]::Own($p.Id)
   $a=$p.TotalProcessorTime.TotalSeconds; Wait 2000; $p.Refresh()
   [void][W]::PostMessage($w,0x8001,$z,[IntPtr]0x202); Wait 500; See $h 'clique no icone'; Shot $h 'b-back'
   [void][W]::ShowWindow($h,6); Wait 700; See $h 'minimizar pelo Windows'
   [void][W]::PostMessage($w,0x8001,$z,[IntPtr]0x202); Wait 500; See $h 'clique no icone'
   [void][W]::PostMessage($h,0x10,$z,$z); Wait 700; See $h 'Alt+F4'; "continua aberto: $(-not $p.HasExited)"; [void][W]::PostMessage($w,0x8001,$z,[IntPtr]0x202); Wait 500; See $h 'clique no icone'
   [void][W]::PostMessage($w,0x111,[IntPtr]2,$z); Wait 500; Shot $h 'b-paused'
   [void][W]::ShowWindow($h,6); Wait 700; [void][W]::PostMessage($w,0x111,[IntPtr]3,$z); "sair escondido: fechou $($p.WaitForExit(4000)), codigo $($p.ExitCode)"
   Select-String -Path $ron -Pattern 'inner_size_points|bandeja' | ForEach-Object { $m=[regex]::Match($_.Line,'outer_position_pixels.{0,140}'); if($m.Success){ $m.Value } else { $_.Line.Trim() } } }
 finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 $keep=Get-Content $ron -Raw; $trayOn | Set-Content -LiteralPath $ron -NoNewline # sem lugar guardado, a janela do teste nasce fora da tela
 $p=Open 'tray' '1500:1054,27;3500:1054,27'
 try { Wait 1300; $h=[W]::Find($p.Id,'Ditto'); See $h 'aberta'; Wait 1200; "X: continua aberto $(-not $p.HasExited)"; See $h 'X'; [void][W]::PostMessage([T]::Own($p.Id),0x8001,$z,[IntPtr]0x202); Wait 500; See $h 'clique no icone'
   Wait 1200; See $h 'X de novo'; [void][W]::PostMessage([T]::Own($p.Id),0x111,[IntPtr]3,$z); "sair: fechou $($p.WaitForExit(4000))"; $trayOn | Set-Content -LiteralPath $ron -NoNewline }
 finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 $env:DITADO_ROTEIRO=''; $p=Start-Process "$PSScriptRoot\app\Ditto.exe" -ArgumentList '--minimizado' -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $was=''
 try { while($t.ElapsedMilliseconds -lt 3000){ $h=[W]::Find($p.Id,'Ditto'); $is="a vista $([W]::IsWindowVisible($h) -and -not [W]::IsIconic($h) -and -not [T]::Cloaked($h)), na barra $([W]::IsWindowVisible($h) -and -not [T]::Cloaked($h))"; if($is -ne $was){ $was=$is; "com --minimizado, $($t.ElapsedMilliseconds) ms: $is" }; Start-Sleep -Milliseconds 5 }
   $p.Refresh(); $a=$p.TotalProcessorTime.TotalSeconds; Wait 2000; $p.Refresh(); "parado na bandeja: $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$a)/2*100,1))% de um nucleo (o teste redesenha sempre)"
   [void][W]::PostMessage([T]::Own($p.Id),0x8001,$z,[IntPtr]0x202); Wait 500; See $h 'clique no icone' } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 ($keep -replace '\\"native_window|"window":.*','') -replace '"bandeja": "true"','"bandeja": "false"' | Set-Content $ron -NoNewline
 $p=Open 'tray' '1500:986,27'; try { Wait 2600; See ([W]::Find($p.Id,'Ditto')) 'com a opcao desligada, minimizar'; [void][W]::PostMessage([W]::Find($p.Id,'Ditto'),0x10,$z,$z); "fechou $($p.WaitForExit(4000))"; Select-String -Path $ron -Pattern 'outer_position_pixels.{0,140}' | ForEach-Object { $_.Matches[0].Value } } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}
if($o -eq 'xoff'){
 $ron="$PSScriptRoot\out\tray\app.ron"; '{"bandeja": "false"}' | Set-Content $ron -NoNewline
 $p=Open 'tray' '1500:1054,27'; try { "com a opcao desligada, o X fechou: $($p.WaitForExit(4000))" } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}
if($o -eq 'size'){
 # abre com o tamanho que uma janela minimizada deixou guardado
 function Size($h,$what){ $r=New-Object W+R; [void][W]::GetWindowRect($h,[ref]$r); "${what}: $($r.Rt-$r.L)x$($r.B-$r.T) em $($r.L),$($r.T)" }
 $ron="$PSScriptRoot\out\size\app.ron"; New-Item -ItemType Directory -Force (Split-Path $ron) | Out-Null
 foreach($g in '160.0,y:64.0|0.0,y:0.0','160.0,y:28.0|-32000.0,y:-32000.0','900.0,y:600.0|-3000.0,y:50.0'){ foreach($how in '','--minimizado'){ if($g -like '900*' -and !$how){ continue } # essa apareceria na tela da pessoa
  $a,$b=$g.Split('|')
  "{`"window`": `"(normal_geometry:(outer_position_pixels:Some((x:$b)),scale_factor:1.0,inner_size_points:(x:$a)),fullscreen:false,maximized:false)`"}" | Set-Content $ron -NoNewline
  $env:DITADOS_DIR=Split-Path $ron; $env:DITADO_ROTEIRO=''; $p=if($how){Start-Process "$PSScriptRoot\app\Ditto.exe" -ArgumentList $how -PassThru}else{Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru}
  try { Wait 1800; $h=[W]::Find($p.Id,'Ditto'); Size $h "guardado $g $how"
    if($a -like '160*'){ if($how){ [void][W]::PostMessage([T]::Own($p.Id),0x8001,[IntPtr]::Zero,[IntPtr]0x202); Wait 500; Size $h '   depois de clicar no icone' }
     [void][W]::PostMessage([T]::Own($p.Id),0x111,[IntPtr]3,[IntPtr]::Zero); [void]$p.WaitForExit(4000); $m=[regex]::Match((Get-Content $ron -Raw),'inner_size_points:.x:[0-9.]*,y:[0-9.]*'); "   ficou guardado: $m" } }
  finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue } } }
}
if($o -eq 'below'){
 # o texto embaixo do anel: nada pode ser digitado antes de soltar o Alt, e depois sai tudo
 $dir="$PSScriptRoot\out\below$alvo"; New-Item -ItemType Directory -Force $dir | Out-Null; "{`"texto-no-anel`": `"true`"$jeito}" | Set-Content "$dir\app.ron" -NoNewline
 $env:DITADO_PAPEL="$dir\typed.txt"; Remove-Item $env:DITADO_PAPEL -ErrorAction SilentlyContinue; $env:DITADO_DIGITAR='1'
 $p=Open "embaixo$alvo" '1500:alt=1;22000:alt=0'; $t=[Diagnostics.Stopwatch]::StartNew(); $all=New-Object Drawing.Bitmap 1440,1500; $g=[Drawing.Graphics]::FromImage($all); $g.Clear([Drawing.Color]::SteelBlue); $n=0
 try { foreach($s in 2600,3400,4200,5000,6000,7500,9000,10500,10560,10620,16000,21500){ Wait ([Math]::Max(1,$s-$t.ElapsedMilliseconds)); $h=[W]::Find($p.Id,'Ditto, anel'); Shot $h "e-ring$alvo"; $b=[Drawing.Image]::FromFile("$PSScriptRoot\out\e-ring$alvo.png"); $g.DrawImage($b,($n%2)*720,[Math]::Floor($n/2)*250); $b.Dispose(); $n++ }
   "digitado enquanto falava: $(Test-Path $env:DITADO_PAPEL)"; Wait ([Math]::Max(1,25500-$t.ElapsedMilliseconds)) } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 $all.Save("$PSScriptRoot\out\below$alvo.png"); $typed=-join (Get-Content $env:DITADO_PAPEL | ForEach-Object { $x=$_.Split('|',3); if($x[1] -ne '0'){ throw 'apagou letras' }; $x[2] }); "digitado: [$typed]"
 $md=Get-ChildItem "$dir\*.md" | Sort-Object LastWriteTime | Select-Object -Last 1; "salvo:"; Get-Content $md.FullName
 Remove-Item Env:DITADO_PAPEL
}
if($o -eq 'frame'){
 # o quadro do texto no alto da tela por uns segundos, sobre um fundo do teste; so essa parte e fotografada
 $dir="$PSScriptRoot\out\frame$alvo"; New-Item -ItemType Directory -Force $dir | Out-Null; "{`"texto-no-anel`": `"true`"$jeito}" | Set-Content "$dir\app.ron" -NoNewline; $env:DITADO_CHIP='1'
 Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Bg : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
 $w=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $bg=New-Object Bg -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;BackColor=[Drawing.Color]::White;Bounds=(New-Object Drawing.Rectangle ([int]($w.Width/2-280)),0,560,250)}
 $p=Open "quadro$alvo" '1500:gravar'; $t=[Diagnostics.Stopwatch]::StartNew(); $all=New-Object Drawing.Bitmap 1120,1000; $g=[Drawing.Graphics]::FromImage($all); $n=0
 try { foreach($s in 4500,9000,17900,18000,18100,18300,18800,20500){ Wait ([Math]::Max(1,$s-300-$t.ElapsedMilliseconds)); if(-not $bg.Visible){ $bg.Show() }; $bg.TopMost=$false; $bg.TopMost=$true; [void][W]::SetWindowPos([W]::Find($p.Id,'Ditto, anel'),[IntPtr](-1),0,0,0,0,0x13); $bg.Refresh(); Wait ([Math]::Max(60,$s-$t.ElapsedMilliseconds))
    $b=New-Object Drawing.Bitmap 560,250; $c=[Drawing.Graphics]::FromImage($b); $c.CopyFromScreen($bg.Left,0,0,0,$b.Size); $ok=$true; foreach($x in 2,557){ foreach($y in 100,247){ if($b.GetPixel($x,$y).ToArgb() -ne [Drawing.Color]::White.ToArgb()){ $ok=$false } } }
    if($ok){ $g.DrawImage($b,($n%2)*560,[Math]::Floor($n/2)*250) }; $n++; if($s -lt 17000){ $bg.Hide() } } } finally { $bg.Close(); Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
 $all.Save("$PSScriptRoot\out\frame$alvo.png"); "$n fotos"
}

if($o -eq 'lightcfg'){
 $dir="$PSScriptRoot\out\lightcfg"; New-Item -ItemType Directory -Force $dir | Out-Null; "{`"x`": `"y`"$jeito}" | Set-Content "$dir\app.ron" -NoNewline
 $p=Open 'lightcfg' '1500:tecla=Ctrl+Comma;2300:move=600,650'
 try { Wait 4200; Shot ([W]::Find($p.Id,'Ditto')) 'k-glow' } finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue }
}

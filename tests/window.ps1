# Testa a janela com uma biblioteca de mentira. Uso: window.ps1 live|ring|pulse|config|minimized|typing
param($parte)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
 [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int i);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 public delegate bool EP(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EP f, IntPtr l);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
 public static IntPtr Find(int pid, string t){ IntPtr r=IntPtr.Zero; EnumWindows((h,l)=>{ uint q; GetWindowThreadProcessId(h,out q); if(q!=pid) return true; var s=new System.Text.StringBuilder(99); GetWindowText(h,s,99); if(s.ToString()==t){ r=h; return false; } return true; },IntPtr.Zero); return r; }
 [StructLayout(LayoutKind.Sequential)] public struct LI { public uint size; public uint time; }
 [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LI i);
 public static double Idle(){ var i=new LI(); i.size=8; GetLastInputInfo(ref i); return ((uint)Environment.TickCount-i.time)/1000.0; }
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
 public static void Click(IntPtr h,int x,int y){ IntPtr l=(IntPtr)((y<<16)|x); PostMessage(h,0x200,IntPtr.Zero,l); System.Threading.Thread.Sleep(120); PostMessage(h,0x201,(IntPtr)1,l); System.Threading.Thread.Sleep(60); PostMessage(h,0x202,IntPtr.Zero,l); }
 public static void Text(IntPtr h,string s){ foreach(char c in s) PostMessage(h,0x102,(IntPtr)c,IntPtr.Zero); }
 public struct R { public int L,T,Rt,B; }
 public static void Hot(){ foreach(byte k in new byte[]{0x11,0x12,0x44}) keybd_event(k,0,0,UIntPtr.Zero); foreach(byte k in new byte[]{0x44,0x12,0x11}) keybd_event(k,0,2,UIntPtr.Zero); }
}
'@
$root = Split-Path $PSScriptRoot; New-Item -ItemType Directory -Force "$PSScriptRoot\out\styles" | Out-Null
function Wait($ms){ $t=[Diagnostics.Stopwatch]::StartNew(); while($t.ElapsedMilliseconds -lt $ms){ [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 10 } }
function Shot($h,$n){ $r=New-Object W+R; [void][W]::GetWindowRect($h,[ref]$r); $b=New-Object Drawing.Bitmap ($r.Rt-$r.L),($r.B-$r.T); $g=[Drawing.Graphics]::FromImage($b); $dc=$g.GetHdc(); [void][W]::PrintWindow($h,$dc,2); $g.ReleaseHdc($dc); $b.Save("$PSScriptRoot\out\$n.png") }
$env:DITADO_MIC="$PSScriptRoot\speech48k.wav"; $env:DITADO_PC="$PSScriptRoot\pc.wav"
# Tudo fora da tela, sem foco e sem teclado: dá para rodar com alguém usando o PC. Cada foto é em ms desde a abertura.
function Run($name,$dir,$plan,$shots){
 $env:DITADOS_DIR="$PSScriptRoot\out\$dir"; $env:DITADO_ROTEIRO=$plan
 $p=Start-Process "$root\tests\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew()
 try { foreach($s in $shots){ Wait ([Math]::Max(1,$s-$t.ElapsedMilliseconds)); $p.Refresh(); if($p.HasExited){"$name fechou sozinho"; return}
   $h=[W]::Find($p.Id,'Ditto'); Shot $h "$name-$s"
   $f=[W]::Find($p.Id,'Ditto, anel'); if($f -ne 0){ Shot $f "$name-$s-strip" }; $fg=[W]::GetForegroundWindow()
   "$name $s ms: faixa $($f -ne 0), foco em janela nossa: $($fg -eq $h -or ($f -ne 0 -and $fg -eq $f))" } }
 finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Wait 300 }
}
switch($parte){
 # segura o Alt de mentira e grava num arquivo cada letra que seria digitada, com a hora
 'live' { $env:DITADO_PAPEL="$PSScriptRoot\out\typed.txt"; Remove-Item $env:DITADO_PAPEL -ErrorAction SilentlyContinue; $env:DITADO_DIGITAR='1'
   Run 'v' 'live' '1500:alt=1;20000:alt=0' @(9000,23500) }
 # o anel de verdade no alto da tela por uns segundos, sobre um fundo do teste; só essa parte é fotografada
 'ring' { $env:DITADOS_DIR="$PSScriptRoot\out\chip"; $env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'
   Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Bg : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
   $w=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $bg=New-Object Bg -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;Bounds=(New-Object Drawing.Rectangle ([int]($w.Width/2-100)),0,200,150)}
   $p=Start-Process "$root\tests\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $all=New-Object Drawing.Bitmap 1200,450; $ag=[Drawing.Graphics]::FromImage($all)
   try { Wait 2300; $bg.Show(); $cpu=0; $colors=@(23,23,23),@(255,255,255),@(70,130,180); $n=0
     foreach($row in 0,1,2){ $c=[Drawing.Color]::FromArgb($colors[$row][0],$colors[$row][1],$colors[$row][2]); $bg.BackColor=$c; $bg.Refresh(); $bg.TopMost=$false; $bg.TopMost=$true; [void][W]::SetWindowPos([W]::Find($p.Id,'Ditto, anel'),[IntPtr](-1),0,0,0,0,0x13); Wait 250
       foreach($col in 0..5){ Wait 330; $b=New-Object Drawing.Bitmap 200,150; $g=[Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($bg.Left,0,0,0,$b.Size)
         # sem o fundo cobrindo tudo, a foto pegaria a tela da pessoa: descarta
         $ok=$true; foreach($x in 1,20,180,198){ foreach($y in 125,148){ if($b.GetPixel($x,$y).ToArgb() -ne $c.ToArgb()){ $ok=$false } } }; if($ok){ $n++; $ag.DrawImage($b,$col*200,$row*150) } } }
     $p.Refresh(); $a=$p.TotalProcessorTime.TotalSeconds; Wait 1500; $p.Refresh(); "$n de 18 fotos; processador $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$a)/1.5*100))% de um nucleo"; $all.Save("$PSScriptRoot\out\ring.png") }
   finally { $bg.Close(); Stop-Process -Id $p.Id -ErrorAction SilentlyContinue } }
 # o anel quadro a quadro, a cada uns 50 ms de fala, sobre um fundo do teste
 'pulse' { $env:DITADOS_DIR="$PSScriptRoot\out\pulse"; $env:DITADO_ROTEIRO=if($env:PLANO){$env:PLANO}else{'1500:gravar'}; $env:DITADO_CHIP='1'
   Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives 'public class Bg : System.Windows.Forms.Form { protected override bool ShowWithoutActivation { get { return true; } } protected override System.Windows.Forms.CreateParams CreateParams { get { var c=base.CreateParams; c.ExStyle|=0x08000000|0x80; return c; } } }'
   $w=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $bg=New-Object Bg -Property @{FormBorderStyle='None';StartPosition='Manual';TopMost=$true;BackColor=[Drawing.Color]::FromArgb(23,23,23);Bounds=(New-Object Drawing.Rectangle ([int]($w.Width/2-60)),0,120,110)}
   $p=Start-Process "$root\tests\app\Ditto.exe" -PassThru; $all=New-Object Drawing.Bitmap 1440,440; $ag=[Drawing.Graphics]::FromImage($all); $n=0
   try { Wait 3300; $bg.Show(); Wait 700
     foreach($i in 0..47){ $b=New-Object Drawing.Bitmap 120,110; $g=[Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($bg.Left,0,0,0,$b.Size)
       $ok=$true; foreach($x in 1,118){ foreach($y in 2,108){ if($b.GetPixel($x,$y).ToArgb() -ne $bg.BackColor.ToArgb()){ $ok=$false } } }; if($ok){ $n++; $ag.DrawImage($b,($i%12)*120,[Math]::Floor($i/12)*110) }; Wait 35 }
     "$n de 48 fotos"; $all.Save("$PSScriptRoot\out\pulse.png") }
   finally { $bg.Close(); Stop-Process -Id $p.Id -ErrorAction SilentlyContinue } }
 # a tela de configuracoes, com lista e sem nenhuma gravacao
 'config' { Remove-Item "$PSScriptRoot\out\config\app.ron" -ErrorAction SilentlyContinue
   Run 'c' 'config' '1500:tecla=Ctrl+Comma;3500:move=600,400;3700:roda=-600;5200:roda=-900' @(3200,4900,6500) }
 'minimized' {
   $env:DITADOS_DIR="$PSScriptRoot\out\minimized"; $env:DITADO_ROTEIRO='4000:gravar;7500:gravar'; $env:DITADO_CHIP='1'
   $p=Start-Process "$root\tests\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $was=''
   try { while($t.ElapsedMilliseconds -lt 12500){ Wait 40; $h=[W]::Find($p.Id,'Ditto'); $f=[W]::Find($p.Id,'Ditto, anel')
       if($t.ElapsedMilliseconds -gt 5500 -and $h -ne 0 -and -not [W]::IsIconic($h)){ [void][W]::ShowWindow($h,7) }
       $r=New-Object W+R; [void][W]::GetWindowRect($f,[ref]$r); $is="principal minimizada $([W]::IsIconic($h)), chip na tela $($r.L -gt -3000 -and $f -ne 0)"; if($is -ne $was){ $was=$is; "$($t.ElapsedMilliseconds) ms: $is" } } }
   finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue } }
 'typing' {
   # aperta o Alt de verdade por uns 4 s, e só com o PC parado
   $env:DITADOS_DIR="$PSScriptRoot\out\typing"; $env:DITADO_ROTEIRO=''; $env:DITADO_DIGITAR='1'; $env:DITADO_ALT='1'
   $w=[Diagnostics.Stopwatch]::StartNew(); while([W]::Idle() -lt 12 -and $w.Elapsed.TotalSeconds -lt 35){ Wait 200 }
   if([W]::Idle() -lt 12){ 'PC em uso: não testei'; return }
   $form=New-Object Windows.Forms.Form -Property @{Text='Alvo do teste';Width=500;Height=200;ShowInTaskbar=$false}
   $box=New-Object Windows.Forms.TextBox -Property @{Multiline=$true;Dock='Fill'}; $form.Controls.Add($box)
   $p=Start-Process "$root\tests\app\Ditto.exe" -PassThru
   try { Wait 2500; if([W]::Idle() -lt 5){ 'PC em uso: não testei'; return }
     $was=[W]::GetForegroundWindow(); $form.Show()
     [W]::keybd_event(0x12,0,0,[UIntPtr]::Zero); [void][W]::SetForegroundWindow($form.Handle); [W]::keybd_event(0x12,0,2,[UIntPtr]::Zero); $form.Activate(); $box.Focus() | Out-Null; Wait 200
     "caixa na frente: $([W]::GetForegroundWindow() -eq $form.Handle)"
     [W]::keybd_event(0xA4,0x38,0,[UIntPtr]::Zero); $t=[Diagnostics.Stopwatch]::StartNew(); $seen=''
     while($t.ElapsedMilliseconds -lt 7000){ Wait 33; [W]::keybd_event(0xA4,0x38,0,[UIntPtr]::Zero); if($box.Text -ne $seen){ $seen=$box.Text; "  $($t.ElapsedMilliseconds) ms, Alt apertado: [$seen]" } }
     [W]::keybd_event(0xA4,0x38,2,[UIntPtr]::Zero); Wait 1000
     "foco continuou na caixa: $([W]::GetForegroundWindow() -eq $form.Handle)"; "no fim: [$($box.Text)]"
     [void][W]::SetForegroundWindow($was) }
   finally { [W]::keybd_event(0xA4,0x38,2,[UIntPtr]::Zero); $form.Close(); Stop-Process -Id $p.Id -ErrorAction SilentlyContinue } }
}

# O Alt nunca pode ficar preso. alt.ps1 <Ditto.exe de teste>
# Aperta o Alt de verdade por uns segundos, só com o PC parado e com o Ditto da pessoa fechado, numa caixa do teste.
param($exe="$PSScriptRoot\app\Ditto.exe")
. "$PSScriptRoot\window.ps1" none
Add-Type 'using System.Runtime.InteropServices; public class A { [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k); public static bool Down(){ return GetAsyncKeyState(0xA4)<0; } }'
$env:DITADOS_DIR="$PSScriptRoot\out\alt"; $env:DITADO_ROTEIRO=''; $env:DITADO_DIGITAR='1'; $env:DITADO_ALT='1'; $env:DITADO_PAPEL=''; Remove-Item Env:DITADO_PAPEL
New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null
$ours=[UIntPtr]0x7D17AD0 # passa pelo gancho do Ditto, como uma repetição que escapou
function Alt($up,$tag=[UIntPtr]::Zero){ [W]::keybd_event(0xA4,0x38,$(if($up){2}else{0}),$tag) }
function Hold($ms){ $t=[Diagnostics.Stopwatch]::StartNew(); while($t.ElapsedMilliseconds -lt $ms){ Alt $false; Wait 33 } }
function Newest(){ $f=Get-ChildItem "$env:DITADOS_DIR\*.wav" | Sort-Object LastWriteTime | Select-Object -Last 1; if($f){ "$($f.Name) $($f.Length)" } }
function Recording(){ $a=Newest; Wait 700; $a -ne (Newest) }
function Real(){ Get-Process Ditto -ErrorAction SilentlyContinue | Where-Object { $_.Path -notlike "$PSScriptRoot\*" } }
if(Real){ 'o Ditto da pessoa está aberto: não testei'; return }
$w=[Diagnostics.Stopwatch]::StartNew(); while([W]::Idle() -lt 12 -and $w.Elapsed.TotalSeconds -lt 90){ Wait 200 }
if([W]::Idle() -lt 12){ 'PC em uso: não testei'; return }
$form=New-Object Windows.Forms.Form -Property @{Text='Alvo do teste';Width=500;Height=200;ShowInTaskbar=$false}
$box=New-Object Windows.Forms.TextBox -Property @{Multiline=$true;Dock='Fill'}; $form.Controls.Add($box)
$p=Start-Process $exe -PassThru
try {
  Wait 2500; if([W]::Idle() -lt 5 -or (Real)){ 'PC em uso: não testei'; return }
  $was=[W]::GetForegroundWindow(); $form.Show()
  [W]::keybd_event(0x12,0,0,[UIntPtr]::Zero); [void][W]::SetForegroundWindow($form.Handle); [W]::keybd_event(0x12,0,2,[UIntPtr]::Zero); $form.Activate(); [void]$box.Focus(); Wait 300
  if([W]::GetForegroundWindow() -ne $form.Handle){ 'a caixa do teste não ficou na frente: não testei'; return }
  $t0=1; Hold 2500; Alt $true; Wait 900
  "1 segurar e soltar:            Alt preso $([A]::Down()), ainda grava $(Recording)"
  Hold 1800; Alt $false $ours; Alt $true; Wait 900
  "2 repeticao escapa e solta:    Alt preso $([A]::Down()), ainda grava $(Recording)"
  Alt $false; Wait 60; Alt $true; Wait 900
  "  depois de um toque no Alt:   Alt preso $([A]::Down()), ainda grava $(Recording)"
  Alt $true $ours; Wait 900
  Hold 1800; Alt $false $ours; Hold 1200
  "3 escapa e continua segurando: Alt a vista $([A]::Down()), ainda grava $(Recording)"
  Alt $true; Wait 900
  "  solta:                       Alt preso $([A]::Down()), ainda grava $(Recording)"
  Alt $true $ours; Wait 900
  Hold 2000; Wait 2600
  "4 o soltar se perde:           Alt preso $([A]::Down()), ainda grava $(Recording)"
  Alt $true; Wait 600
  "na caixa: [$($box.Text)]"
  [void][W]::SetForegroundWindow($was)
} finally { if($t0){ 'terminou' }; Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Wait 200; Alt $true; $form.Close(); "no fim, Alt preso: $([A]::Down())" }

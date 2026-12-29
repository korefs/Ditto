# a tela de configuracoes com um app.ron: screen.ps1 <nome> <json> <roteiro> <momentos em ms>
param($nome,$ron,$plano,[int[]]$em)
. "$PSScriptRoot\window.ps1" none
Add-Type 'using System; using System.Runtime.InteropServices; public class T { [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int p); public static IntPtr Own(int pid){ IntPtr h=IntPtr.Zero; while((h=FindWindowEx(IntPtr.Zero,h,"DittoBandeja",null))!=IntPtr.Zero){ int q; GetWindowThreadProcessId(h,out q); if(q==pid) return h; } return h; } }'
$env:DITADOS_DIR="$PSScriptRoot\out\styles\$nome"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $ron | Set-Content "$env:DITADOS_DIR\app.ron" -NoNewline
$env:DITADO_ROTEIRO=$plano; $p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew()
try { foreach($s in $em){ Wait ([Math]::Max(1,$s-$t.ElapsedMilliseconds)); Shot ([W]::Find($p.Id,'Ditto')) "styles\$nome-$s" }
 [void][W]::PostMessage([T]::Own($p.Id),0x111,[IntPtr]3,[IntPtr]::Zero); "$nome fechou: $($p.WaitForExit(4000))"; Select-String -Path "$env:DITADOS_DIR\app.ron" -Pattern '"(anel|luz-.*|minhas-cores|vidro.*|fundo|texto-por-cima)":' | ForEach-Object { $_.Line.Trim() } } finally { Stop-Process -Id $p.Id -EA 0 }

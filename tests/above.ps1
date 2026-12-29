# por 12 s: o anel segue na tela, e que janela (so a classe e o programa) aparece por cima dele?
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public class A { [StructLayout(LayoutKind.Sequential)] public struct R{public int L,T,Rt,B;}
[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,uint c);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out R r);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder s,int n);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p,IntPtr a,string c,string t);
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h,int a,out int v,int n);
public static string Over(uint pid){ IntPtr h=IntPtr.Zero; uint p; do{ h=FindWindowEx(IntPtr.Zero,h,null,"Ditto, anel"); if(h==IntPtr.Zero) return "sem janela"; GetWindowThreadProcessId(h,out p);}while(p!=pid);
 R r; GetWindowRect(h,out r); if(r.L< -3000) return "fora da tela"; string o="na tela, visivel "+IsWindowVisible(h); int cx=(r.L+r.Rt)/2;
 for(IntPtr w=GetWindow(h,3); w!=IntPtr.Zero; w=GetWindow(w,3)){ if(!IsWindowVisible(w)) continue; int c; DwmGetWindowAttribute(w,14,out c,4); if(c!=0) continue; R q; GetWindowRect(w,out q); if(q.L<cx+50&&q.Rt>cx-50&&q.T<100&&q.B>0){ var s=new StringBuilder(99); GetClassName(w,s,99); GetWindowThreadProcessId(w,out p); o+=" | por cima: "+s+" ("+System.Diagnostics.Process.GetProcessById((int)p).ProcessName+") "+q.L+","+q.T+" "+(q.Rt-q.L)+"x"+(q.B-q.T);} } return o; } }
'@
$env:DITADOS_DIR="$PSScriptRoot\out\chip"; New-Item -ItemType Directory -Force $env:DITADOS_DIR | Out-Null; $env:DITADO_ROTEIRO='1500:gravar'; $env:DITADO_CHIP='1'
$p=Start-Process "$PSScriptRoot\app\Ditto.exe" -PassThru; $t=[Diagnostics.Stopwatch]::StartNew(); $was=''
try { while($t.ElapsedMilliseconds -lt 12000){ $is=[A]::Over($p.Id); if($is -ne $was){ $was=$is; "$($t.ElapsedMilliseconds) ms: $is" }; Start-Sleep -Milliseconds 30 } }
finally { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; Remove-Item "$PSScriptRoot\out\chip\*.wav" -ErrorAction SilentlyContinue }

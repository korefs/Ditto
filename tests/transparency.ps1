# Windows, PowerShell 7. Passe o Ditto.exe compilado com --features teste.
# Simula a perda do alfa só na faixa do teste, sem reiniciar o DWM.
param([Parameter(Mandatory)][string]$exe)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\window.ps1" none
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing,System.ComponentModel.Primitives,System.Windows.Forms.Primitives @'
using System;
using System.Runtime.InteropServices;
public class Backdrop : System.Windows.Forms.Form {
    protected override bool ShowWithoutActivation => true;
    protected override System.Windows.Forms.CreateParams CreateParams {
        get { var p = base.CreateParams; p.ExStyle |= 0x08000080; return p; }
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Blur { public uint flags; public int enabled; public IntPtr region; public int transition; }
    [DllImport("dwmapi.dll")]
    static extern int DwmEnableBlurBehindWindow(IntPtr hwnd, ref Blur blur);
    public static void DisableAlpha(IntPtr hwnd) {
        var blur = new Blur { flags = 1, enabled = 0 };
        Marshal.ThrowExceptionForHR(DwmEnableBlurBehindWindow(hwnd, ref blur));
    }
}
'@

$dir = New-Item -ItemType Directory -Path "$PSScriptRoot\out\alpha-$([guid]::NewGuid())"
$env:DITADOS_DIR = $dir.FullName
$env:DITADO_MIC = "$dir\sample.wav"
$env:DITADO_PC = $env:DITADO_MIC
$env:DITADO_CHIP = '1'
# O motor descarta comandos durante o carregamento, mais lento no build de debug.
$env:DITADO_ROTEIRO = '6500:gravar'
Remove-Item Env:DITADO_DIGITAR -ErrorAction SilentlyContinue
'{"lingua":"en","fundo":"sombra","anel":"pulsar","corretor":"nenhum","durante":"nada","volume-dos-sons":"0"}' | Set-Content "$dir\app.ron" -NoNewline
New-Item -ItemType File "$dir\cohere-nano.offered" | Out-Null
$stream = New-Object -ComObject SAPI.SpFileStream
$voice = New-Object -ComObject SAPI.SpVoice
$stream.Open($env:DITADO_MIC, 3, $false)
try {
    $voice.AudioOutputStream = $stream
    [void]$voice.Speak('This is a test of a transparent window. The sun is shining and the sky is blue.')
} finally { $stream.Close() }

$bg = [Backdrop]::new()
$bg.FormBorderStyle = 'None'
$bg.StartPosition = 'Manual'
$bg.TopMost = $true
$bg.BackColor = [Drawing.Color]::FromArgb(170,210,240)
$pixel = [Drawing.Bitmap]::new(1,1)
$g = [Drawing.Graphics]::FromImage($pixel)
function Assert-Transparent {
    $r = New-Object W+R
    if (![W]::GetWindowRect($h,[ref]$r) -or $r.L -lt 0) { throw 'A faixa não apareceu.' }
    if ([W]::GetForegroundWindow() -eq $h) { throw 'A faixa roubou o foco.' }
    foreach ($x in ($r.L+8),($r.Rt-8)) {
        foreach ($y in 9,([int]($r.B/2)),($r.B-8)) {
            $g.CopyFromScreen($x,$y,0,0,$pixel.Size)
            if ($pixel.GetPixel(0,0).ToArgb() -ne $bg.BackColor.ToArgb()) {
                throw "Fundo da faixa opaco em ($x,$y)."
            }
        }
    }
}
try {
    $p = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
    $r = New-Object W+R
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Wait 6600
    do {
        Wait 100
        if ($p.HasExited -or $timer.ElapsedMilliseconds -gt 15000) { throw 'A faixa não apareceu.' }
        $h = [W]::Find($p.Id,'Ditto, anel')
    } until ($h -and [W]::GetWindowRect($h,[ref]$r) -and $r.L -ge 0)
    $bg.SetBounds($r.L-10,0,$r.Rt-$r.L+20,$r.B+10)
    $bg.Show()
    $bg.TopMost = $false
    $bg.TopMost = $true
    $bg.Refresh()
    [void][W]::SetWindowPos($bg.Handle,[IntPtr](-1),0,0,0,0,0x13)
    [void][W]::SetWindowPos($h,[IntPtr](-1),0,0,0,0,0x13)
    Wait 300
    Assert-Transparent
    'Fundo transparente antes da falha.'
    # Confere que a falha foi realmente induzida, mesmo se coincidir com a recuperação.
    $timer.Restart()
    do {
        [Backdrop]::DisableAlpha($h)
        Wait 60
        $g.CopyFromScreen($r.L+8,9,0,0,$pixel.Size)
        if ($timer.ElapsedMilliseconds -gt 1000) { throw 'Não foi possível reproduzir o fundo preto.' }
    } until ($pixel.GetPixel(0,0).ToArgb() -eq [Drawing.Color]::Black.ToArgb())
    'Perda de transparência confirmada.'
    Wait 1000
    Assert-Transparent
    'A faixa recuperou a transparência durante a fala.'
} finally {
    $bg.Dispose()
    $g.Dispose()
    $pixel.Dispose()
    if ($p -and !$p.HasExited) { Stop-Process -Id $p.Id }
}

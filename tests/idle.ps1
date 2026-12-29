# so mede, sem tocar: quanto um processo gasta agora
param([int]$id,$s=4)
$p=Get-Process -Id $id; $a=$p.TotalProcessorTime.TotalSeconds; Start-Sleep $s; $p.Refresh(); "$id gasta $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$a)/$s*100,1))% de um nucleo, $([math]::Round(($p.TotalProcessorTime.TotalSeconds-$a)/$s*100/[Environment]::ProcessorCount,1))% do processador todo; total $([math]::Round($p.TotalProcessorTime.TotalSeconds)) s; janela a vista: $($p.MainWindowHandle -ne 0)"

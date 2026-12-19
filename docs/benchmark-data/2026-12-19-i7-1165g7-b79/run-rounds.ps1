param([string]$Exe, [string]$Dll, [string]$Out, [int]$Rounds = 3)
# Runs the profile preset alternately with the C++ AVX2 and AVX-512 backends; logs the power mode
# before each run and the wall time of each run.
Add-Type -Namespace P3 -Name Pw -MemberDefinition '[DllImport("powrprof.dll")] public static extern uint PowerGetEffectiveOverlayScheme(out Guid g);'
$log = Join-Path $Out 'rounds.log'
for ($r = 1; $r -le $Rounds; $r++) {
    foreach ($b in 'avx2', 'avx512') {
        $g = [Guid]::Empty
        [P3.Pw]::PowerGetEffectiveOverlayScheme([ref]$g) | Out-Null
        $ac = (Get-CimInstance Win32_Battery).BatteryStatus
        $file = Join-Path $Out "r$r-$b.json"
        $start = Get-Date
        "$(Get-Date -Format s) round $r $b start; overlay $g; battery status $ac" | Add-Content $log
        & $Exe run --preset profile --cpp-lib $Dll --cpp-backend $b --out $file 2> (Join-Path $Out "r$r-$b.stderr.txt")
        $code = $LASTEXITCODE
        $secs = [int]((Get-Date) - $start).TotalSeconds
        "$(Get-Date -Format s) round $r $b exit $code after $secs s" | Add-Content $log
    }
}
"$(Get-Date -Format s) all done" | Add-Content $log

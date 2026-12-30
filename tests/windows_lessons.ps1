# Windows derslerindeki komutları dersteki sırayla çalıştırır.
# windows_lessons_test.rs çağırır; Windows PowerShell 5.1'de de çalışmalıdır.
#
# Dosyadaki satırlar: "# ders" yeni ders, "? komut" yalnızca denetlenecek
# komut, gerisi çalıştırılacak komut. Her ders kendi geçici klasöründe başlar.
param([string]$Lines)

$wrong = @()
$quiet = '^(cd|copy|del|Set-)|>|\| clip$|; cd '
$parser = [System.Management.Automation.Language.Parser]
$binder = [System.Management.Automation.Language.StaticParameterBinder]
$isCommand = { $args[0] -is [System.Management.Automation.Language.CommandAst] }

$made = @()

function Remove-Home {
    Set-Location ([IO.Path]::GetTempPath())
    foreach ($old in $script:made) { Remove-Item -Recurse -Force $old }
    $script:made = @()
}

function New-Home {
    Remove-Home
    $root = Join-Path ([IO.Path]::GetTempPath()) ('nova-ders-' + [guid]::NewGuid())
    $script:made = @($root)
    [void](New-Item -ItemType Directory $root, (Join-Path $root 'Downloads'))
    foreach ($name in 'notes.txt', 'paper.pdf', 'my photo.jpg') {
        Set-Content (Join-Path $root $name) 'invoice 42'
    }
    Set-Content (Join-Path $root 'script.ps1') "'merhaba'"
    $big = [IO.File]::Create((Join-Path $root 'big.bin'))
    $big.SetLength(600MB)
    $big.Close()
    (Get-PSProvider FileSystem).Home = $root
    Set-Location $root
}

foreach ($line in Get-Content $Lines -Encoding UTF8) {
    if ($line.StartsWith('# ')) {
        "== $line"
        New-Home
        continue
    }
    $only = $line.StartsWith('? ')
    $line = $line.TrimStart('? ')
    "PS> $line"

    $tokens = $null; $errors = $null
    $tree = $parser::ParseInput($line, [ref]$tokens, [ref]$errors)
    if ($errors) { $wrong += "$line : $($errors[0].Message)"; continue }
    if ($only) {
        foreach ($call in $tree.FindAll($isCommand, $true)) {
            $found = Get-Command $call.GetCommandName() -ErrorAction SilentlyContinue
            if (-not $found) { $wrong += "$line : komut yok"; continue }
            if ($found.CommandType -eq 'Application') { continue }
            foreach ($bad in $binder::BindCommand($call).BindingExceptions.Values) {
                $wrong += "$line : $($bad.BindingException.Message)"
            }
        }
        continue
    }
    try {
        $ErrorActionPreference = 'Stop'
        $global:LASTEXITCODE = 0
        # Noktayla çağrı klasör değişikliğini de sonraki satıra taşır.
        $said = . ([scriptblock]::Create($line)) | Out-String -Width 120
        $said.TrimEnd() -split "`n" | Select-Object -First 12 | ForEach-Object { "    $_" }
        if ($global:LASTEXITCODE) { $wrong += "$line : çıkış $global:LASTEXITCODE" }
        if (-not $said.Trim() -and $line -notmatch $quiet) { $wrong += "$line : boş" }
    }
    catch { $wrong += "$line : $_" }
    finally { $ErrorActionPreference = 'Continue' }
}

# Dersin anlattığı hata adları gerçekten yazılıyor mu?
foreach ($pair in @(@('nova-yok-boyle', 'CommandNotFound'), @('cd C:\nova-yok', 'PathNotFound'))) {
    try { & ([scriptblock]::Create("`$ErrorActionPreference='Stop'; $($pair[0])")) }
    catch {
        $id = $_.FullyQualifiedErrorId
        "$($pair[0]) -> $id"
        if ($id -notlike "*$($pair[1])*") { $wrong += "$($pair[0]) : $id" }
    }
}

Remove-Home

if ($wrong) {
    'YANLIŞ:'
    $wrong
    exit 1
}
'Hepsi çalıştı.'
exit 0

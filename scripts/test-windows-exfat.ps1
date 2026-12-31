# Disposable GitHub-hosted VM only. No disk or path arguments are accepted.
# See Microsoft Learn Get-DiskImage example 4 for the image association.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($args.Count -or !$IsWindows -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:GITHUB_EVENT_NAME -cne 'push' -or
    $env:GITHUB_REF -cnotin @('refs/heads/codex/rust-gpui', 'refs/heads/develop') -or
    $env:GITHUB_REPOSITORY -cne 'kunstmusik/blue' -or $env:BLUE_TEST_EXPORT_DIR) {
    throw 'Expected a clean hosted Windows push on codex/rust-gpui or develop.'
}

$user = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($user)
if (!$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'The hosted runner requires an existing administrator token. No elevation attempted.'
}

$case = 'engine::offline::tests::offline_wave_publication_on_selected_volume'
$listed = @(cargo test --frozen --bin Blue -- --ignored --exact $case --list)
if ($LASTEXITCODE -ne 0 -or $listed -cnotcontains "${case}: test") {
    throw 'The warmed desktop test was not found.'
}

# Restrict the entire DiskPart input to one ASCII create command in runner temp.
$base = Get-Item -LiteralPath $env:RUNNER_TEMP
if (!$base.PSIsContainer -or $base.FullName -notmatch '^[a-z]:\\[a-z0-9_ .\\-]+$') {
    throw 'Expected a local runner temp directory.'
}
for ($dir = $base; $dir; $dir = $dir.Parent) {
    if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Redirected temp path.' }
}
$tag = [guid]::NewGuid().ToString('N')
$label = 'Blue' + $tag.Substring(0, 7)
$root = New-Item -ItemType Directory -Path (Join-Path $base.FullName "blue-$tag")
$file = Join-Path $root.FullName "$tag.vhdx"
$plan = Join-Path $root.FullName 'create.txt'

function Assert-PrivateRoot {
    $current = Get-Item -LiteralPath $root.FullName
    if (!$current.PSIsContainer -or $current.CreationTimeUtc -ne $root.CreationTimeUtc -or
        ($current.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Temporary directory changed.'
    }
}

function Get-ImageIdentity {
    Assert-PrivateRoot
    $item = Get-Item -LiteralPath $file
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a regular VHDX.'
    }
    $fileId = & "$env:SystemRoot\System32\fsutil.exe" file queryfileid $file
    if ($LASTEXITCODE -ne 0 -or $fileId -isnot [string] -or $fileId -notmatch '0x[0-9a-f]+\s*$') { throw 'Cannot identify VHDX.' }
    return $fileId
}

function Get-OwnedImage {
    if ((Get-ImageIdentity) -ne $identity) { throw 'Attached image changed.' }
    $image = @(Get-DiskImage -ImagePath $file)
    if ($image.Count -ne 1 -or $image[0].ImagePath -ne $file -or
        $image[0].Attached -isnot [bool] -or !$image[0].Attached -or
        $image[0].Size -ne 128MB -or !$image[0].DevicePath -or
        ($devicePath -and $image[0].DevicePath -ne $devicePath)) {
        throw 'Cannot prove ownership of the attached image.'
    }
    return $image[0]
}

function Assert-NotInUse($device) {
    foreach ($flag in 'IsBoot', 'IsSystem', 'IsOffline', 'IsReadOnly') {
        if ($device.$flag -isnot [bool] -or $device.$flag) {
            throw "Unsafe or unknown storage property: $flag"
        }
    }
}

function Get-OwnedDisk {
    $disks = @(Get-OwnedImage | Get-Disk)
    if ($disks.Count -ne 1) { throw 'Expected one disk for this VHDX.' }
    $disk = $disks[0]
    Assert-NotInUse $disk
    if ([string]$disk.BusType -ne 'File Backed Virtual' -or $disk.Size -ne 128MB -or
        !$disk.UniqueId -or ($diskId -and $disk.UniqueId -ne $diskId)) {
        throw 'Expected a private, writable file-backed virtual disk.'
    }
    return $disk
}

function Get-OwnedPartition {
    $partitions = @(Get-OwnedDisk | Get-Partition)
    if ($partitions.Count -ne 1 -or !$created.ObjectId -or
        $partitions[0].ObjectId -ne $created.ObjectId -or
        $partitions[0].DriveLetter -notmatch '^[A-Z]$') {
        throw 'Expected the newly created partition.'
    }
    Assert-NotInUse $partitions[0]
    return $partitions[0]
}

$identity = $null
$scriptFile = $null
$devicePath = $null
$diskId = $null
$command = "create vdisk file=`"$file`" maximum=128 type=expandable`r`n"
try {
    Assert-PrivateRoot
    $sid = $user.User.Value
    $acl = Get-Acl -LiteralPath $root.FullName
    $acl.SetSecurityDescriptorSddlForm("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;$sid)")
    Set-Acl -LiteralPath $root.FullName -AclObject $acl
    if (Test-Path -LiteralPath $file) { throw 'Image already exists.' }
    $scriptFile = [IO.File]::Open($plan, 'CreateNew', 'Write', 'Read')
    try {
        $bytes = [Text.Encoding]::ASCII.GetBytes($command)
        $scriptFile.Write($bytes, 0, $bytes.Length)
    } finally {
        $scriptFile.Dispose()
    }
    $lock = [IO.File]::OpenRead($plan)
    try {
        if ([IO.File]::ReadAllText($plan) -cne $command) { throw 'Unexpected creation script.' }
        & "$env:SystemRoot\System32\diskpart.exe" /s $plan
    } finally {
        $lock.Dispose()
    }
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the disposable VHDX.' }
    $identity = Get-ImageIdentity
    Mount-DiskImage -ImagePath $file -NoDriveLetter
    # Requery the live device. Mount's return value need not contain an updated path.
    $devicePath = (Get-OwnedImage).DevicePath
    $disk = Get-OwnedDisk
    if ([string]$disk.PartitionStyle -ne 'RAW') { throw 'Expected a blank disk.' }
    $diskId = $disk.UniqueId
    Initialize-Disk -InputObject $disk -PartitionStyle MBR
    $created = New-Partition -InputObject (Get-OwnedDisk) -UseMaximumSize -AssignDriveLetter
    $null = Format-Volume -Partition (Get-OwnedPartition) -FileSystem exFAT -NewFileSystemLabel $label -Confirm:$false
    $partition = Get-OwnedPartition
    $volumes = @($partition | Get-Volume)
    if ($volumes.Count -ne 1 -or $volumes[0].FileSystem -ne 'exFAT' -or
        $volumes[0].FileSystemLabel -ne $label -or $volumes[0].DriveLetter -ne $partition.DriveLetter) {
        throw 'Cannot verify the disposable exFAT volume.'
    }
    $drive = [IO.DriveInfo]::new([string]$partition.DriveLetter)
    if ($drive.DriveFormat -ne 'exFAT' -or $drive.VolumeLabel -ne $label) { throw 'Drive changed.' }
    Write-Host "$env:GITHUB_SHA $([Environment]::OSVersion) $($disk.BusType) $($drive.DriveFormat)"
    $folder = New-Item -ItemType Directory -Path (Join-Path $drive.Name $tag)
    $env:BLUE_TEST_EXPORT_DIR = $folder.FullName
    cargo test --frozen --bin Blue -- --ignored --exact $case | Tee-Object -Variable result
    if ($LASTEXITCODE -ne 0 -or $result -cnotcontains "test $case ... ok" -or
        !($result -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
        throw 'Expected exactly one named WAV publication pass.'
    }
    if (Get-ChildItem -LiteralPath $folder.FullName -Force) { throw 'Unclean export directory.' }
} finally {
    $env:BLUE_TEST_EXPORT_DIR = $null
    if ($devicePath) {
        $detach = Dismount-DiskImage -InputObject (Get-OwnedImage) -AsJob
        if (!(Wait-Job -Job $detach -Timeout 30)) { throw 'VHDX detach timed out.' }
        Receive-Job -Job $detach -ErrorAction Stop
    }
    if ($identity) {
        $detached = @(Get-DiskImage -ImagePath $file)
        if ($detached.Count -ne 1 -or $detached[0].ImagePath -ne $file -or
            $detached[0].Attached -isnot [bool] -or $detached[0].Attached -or
            (Get-ImageIdentity) -ne $identity) {
            throw 'Image still attached or replaced. Leaving it for hosted VM disposal.'
        }
        [IO.File]::Delete($file)
    }
    Assert-PrivateRoot
    if ($scriptFile -and [IO.File]::ReadAllText($plan) -ceq $command) { [IO.File]::Delete($plan) }
    [IO.Directory]::Delete($root.FullName)
    if (Test-Path -LiteralPath $root.FullName) { throw 'VHDX cleanup failed.' }
    Write-Host 'Verified VHDX detachment and scratch cleanup.'
}

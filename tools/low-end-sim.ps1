<#
.SYNOPSIS
  Runs Clutch with the resources of a weak PC, to measure how it behaves on one.

.DESCRIPTION
  Starts Clutch inside a Windows job object that caps its CPU time, pins it to a few cores
  and limits its memory. Every process Clutch starts (browser sources, the encoder helpers)
  stays in the job. The game you test with runs outside it, as it would on a real PC, but
  shares the cores you pin Clutch to only if you pin it too.

  -Simulate also sets CLUTCH_SIMULATE_HW, so the hardware probe reports the weak PC and
  (with no-hw-encoders) only software encoders are offered. Settings -> Performance then
  shows "Simulated hardware".

  This limits Clutch, not the GPU: a strong GPU still renders and encodes fast. Use a real
  low-end laptop to judge GPU-bound behaviour.

.PARAMETER Exe
  The Clutch executable. Default: target\release\clutch.exe, else target\debug\clutch.exe.

.PARAMETER Cores
  How many logical processors Clutch may run on (the first N). Default 4.

.PARAMETER CpuPercent
  Hard cap on the job's share of all CPU time, 1-100. Default 50.

.PARAMETER MemoryGB
  Most memory Clutch and its child processes may commit together. Default 4.

.PARAMETER Simulate
  Value for CLUTCH_SIMULATE_HW, e.g. "cores=2,memory=4,no-hw-encoders,igpu". Default: none.

.PARAMETER ClutchHome
  A CLUTCH_HOME folder to run with (keeps your own settings untouched). Default: none.

.EXAMPLE
  pwsh tools\low-end-sim.ps1 -Cores 2 -CpuPercent 40 -MemoryGB 4 -Simulate "cores=2,memory=4,no-hw-encoders"
#>
[CmdletBinding()]
param(
    [string]$Exe,
    [ValidateRange(1, 256)][int]$Cores = 4,
    [ValidateRange(1, 100)][int]$CpuPercent = 50,
    [ValidateRange(1, 1024)][double]$MemoryGB = 4,
    [string]$Simulate,
    [string]$ClutchHome
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

if (-not $Exe) {
    $Exe = @('target\release\clutch.exe', 'target\debug\clutch.exe') |
        ForEach-Object { Join-Path $root $_ } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if (-not $Exe) { throw 'No clutch.exe found; build it first or pass -Exe.' }
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class LowEndJob {
    [StructLayout(LayoutKind.Sequential)]
    struct BasicLimits {
        public long PerProcessUserTimeLimit;
        public long PerJobUserTimeLimit;
        public uint LimitFlags;
        public UIntPtr MinimumWorkingSetSize;
        public UIntPtr MaximumWorkingSetSize;
        public uint ActiveProcessLimit;
        public UIntPtr Affinity;
        public uint PriorityClass;
        public uint SchedulingClass;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct IoCounters {
        public ulong ReadOperationCount, WriteOperationCount, OtherOperationCount;
        public ulong ReadTransferCount, WriteTransferCount, OtherTransferCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ExtendedLimits {
        public BasicLimits Basic;
        public IoCounters Io;
        public UIntPtr ProcessMemoryLimit;
        public UIntPtr JobMemoryLimit;
        public UIntPtr PeakProcessMemoryUsed;
        public UIntPtr PeakJobMemoryUsed;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct CpuRateInfo {
        public uint ControlFlags;
        public uint CpuRate;
    }

    const int ExtendedLimitInformation = 9;
    const int CpuRateControlInformation = 15;
    const uint LIMIT_AFFINITY = 0x10;
    const uint LIMIT_JOB_MEMORY = 0x200;
    const uint LIMIT_KILL_ON_JOB_CLOSE = 0x2000;
    const uint CPU_RATE_ENABLE = 0x1;
    const uint CPU_RATE_HARD_CAP = 0x4;

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern IntPtr CreateJobObject(IntPtr attributes, string name);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool SetInformationJobObject(IntPtr job, int kind, IntPtr info, uint size);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

    static void Set<T>(IntPtr job, int kind, T value) {
        int size = Marshal.SizeOf(typeof(T));
        IntPtr p = Marshal.AllocHGlobal(size);
        try {
            Marshal.StructureToPtr(value, p, false);
            if (!SetInformationJobObject(job, kind, p, (uint)size))
                throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        } finally {
            Marshal.FreeHGlobal(p);
        }
    }

    // The job handle stays open while this PowerShell session runs; closing it ends Clutch.
    public static IntPtr Create(ulong affinity, uint cpuPercent, ulong memoryBytes) {
        IntPtr job = CreateJobObject(IntPtr.Zero, null);
        if (job == IntPtr.Zero)
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        var limits = new ExtendedLimits();
        limits.Basic.LimitFlags = LIMIT_AFFINITY | LIMIT_JOB_MEMORY | LIMIT_KILL_ON_JOB_CLOSE;
        limits.Basic.Affinity = new UIntPtr(affinity);
        limits.JobMemoryLimit = new UIntPtr(memoryBytes);
        Set(job, ExtendedLimitInformation, limits);
        var rate = new CpuRateInfo();
        rate.ControlFlags = CPU_RATE_ENABLE | CPU_RATE_HARD_CAP;
        rate.CpuRate = cpuPercent * 100; // in 1/100 of a percent
        Set(job, CpuRateControlInformation, rate);
        return job;
    }

    public static void Assign(IntPtr job, IntPtr process) {
        if (!AssignProcessToJobObject(job, process))
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
}
'@

$logical = [Environment]::ProcessorCount
$use = [Math]::Min($Cores, [Math]::Min($logical, 64))
$affinity = if ($use -ge 64) { [UInt64]::MaxValue } else { ([UInt64]1 -shl $use) - 1 }
$memory = [UInt64]($MemoryGB * 1GB)

$job = [LowEndJob]::Create($affinity, [uint32]$CpuPercent, $memory)

$info = New-Object System.Diagnostics.ProcessStartInfo $Exe
$info.UseShellExecute = $false
$info.WorkingDirectory = Split-Path -Parent $Exe
if ($Simulate) { $info.Environment['CLUTCH_SIMULATE_HW'] = $Simulate }
if ($ClutchHome) { $info.Environment['CLUTCH_HOME'] = (Resolve-Path $ClutchHome).Path }

# Clutch is assigned right after it starts, before its first window: everything it starts
# from then on is in the job too.
$process = [System.Diagnostics.Process]::Start($info)
[LowEndJob]::Assign($job, $process.Handle)

Write-Host ("Clutch (pid {0}) limited to {1} of {2} logical processors, {3}% CPU, {4} GB memory" -f `
    $process.Id, $use, $logical, $CpuPercent, $MemoryGB)
if ($Simulate) { Write-Host "Simulated hardware: $Simulate" }
Write-Host 'Close Clutch (or this window) to end the test.'
$process.WaitForExit()
Write-Host ("Clutch exited with code {0}" -f $process.ExitCode)

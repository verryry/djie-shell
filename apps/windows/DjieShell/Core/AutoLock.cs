using System;
using System.Runtime.InteropServices;
using Microsoft.UI.Dispatching;

namespace DjieShell;

/// <summary>Kapan vault dikunci lagi. Default "never": app langsung terbuka (kunci di Credential Manager).</summary>
internal enum AutoLockMode { Never, Idle15, Sleep, Launch }

internal static class AutoLock
{
    public const string SettingKey = "vault.autoLock";
    private const string Target = Config.CredPrefix + "vault-key-auto";

    public static AutoLockMode Mode
    {
        get => Enum.TryParse<AutoLockMode>(Settings.Str(SettingKey), true, out var m) ? m : AutoLockMode.Never;
        set => Settings.Set(SettingKey, value.ToString());
    }

    public static string Title(AutoLockMode m) => m switch
    {
        AutoLockMode.Never => L.T("Tidak pernah (buka otomatis)"),
        AutoLockMode.Idle15 => L.T("Setelah 15 menit tidak dipakai"),
        AutoLockMode.Sleep => L.T("Saat PC tidur atau layar dikunci"),
        _ => L.T("Setiap app dibuka"),
    };

    /// <summary>Kunci vault untuk buka otomatis — di Credential Manager (terenkripsi per akun Windows), tanpa Windows Hello.</summary>
    public static void Remember(byte[] key) { if (Mode == AutoLockMode.Launch) Forget(); else CredentialStore.Save(Target, key); }
    public static byte[]? Read() => Mode == AutoLockMode.Launch ? null : CredentialStore.Read(Target);
    public static void Forget() => CredentialStore.Delete(Target);
}

/// <summary>Memantau tidak dipakai (GetLastInputInfo), layar terkunci, dan tidur (jeda timer), lalu memanggil lock.</summary>
internal sealed class AutoLocker
{
    private DispatcherQueueTimer? _timer;
    private DateTime _lastTick;

    public void Start(DispatcherQueue dq, Action lockVault)
    {
        Stop();
        var mode = AutoLock.Mode;
        if (mode is AutoLockMode.Never or AutoLockMode.Launch) return;
        _lastTick = DateTime.UtcNow;
        _timer = dq.CreateTimer();
        _timer.Interval = TimeSpan.FromSeconds(10);
        _timer.Tick += (_, _) =>
        {
            var now = DateTime.UtcNow;
            var slept = (now - _lastTick).TotalSeconds > 60; // timer berhenti saat PC tidur
            _lastTick = now;
            var lockIt = mode == AutoLockMode.Idle15 ? IdleTime() > TimeSpan.FromMinutes(15) : slept || WorkstationLocked();
            if (lockIt) { Stop(); lockVault(); }
        };
        _timer.Start();
    }

    public void Stop() { _timer?.Stop(); _timer = null; }

    [StructLayout(LayoutKind.Sequential)] private struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
    [DllImport("user32.dll")] private static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
    [DllImport("user32.dll", SetLastError = true)] private static extern IntPtr OpenInputDesktop(uint dwFlags, bool fInherit, uint dwDesiredAccess);
    [DllImport("user32.dll")] private static extern bool SwitchDesktop(IntPtr hDesktop);
    [DllImport("user32.dll")] private static extern bool CloseDesktop(IntPtr hDesktop);

    private static TimeSpan IdleTime()
    {
        var info = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf<LASTINPUTINFO>() };
        return GetLastInputInfo(ref info) ? TimeSpan.FromMilliseconds(unchecked((uint)Environment.TickCount - info.dwTime)) : TimeSpan.Zero;
    }

    /// <summary>Layar terkunci: desktop input tidak bisa dibuka/diaktifkan dari sesi ini.</summary>
    private static bool WorkstationLocked()
    {
        const uint DESKTOP_SWITCHDESKTOP = 0x0100;
        var h = OpenInputDesktop(0, false, DESKTOP_SWITCHDESKTOP);
        if (h == IntPtr.Zero) return true;
        try { return !SwitchDesktop(h); } finally { CloseDesktop(h); }
    }
}

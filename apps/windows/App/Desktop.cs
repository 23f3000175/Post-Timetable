using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media.Imaging;
using Microsoft.Win32;
using PostTimetable.Core;

namespace PostTimetable;

/// <summary>Encrypts the sign-ins so that only this Windows user can read them.</summary>
sealed class WindowsVault : IVault
{
    static readonly byte[] Purpose = "Post Timetable accounts"u8.ToArray();
    public string Lock(string plain) => Convert.ToBase64String(ProtectedData.Protect(Encoding.UTF8.GetBytes(plain), Purpose, DataProtectionScope.CurrentUser));
    public string Unlock(string locked) => Encoding.UTF8.GetString(ProtectedData.Unprotect(Convert.FromBase64String(locked), Purpose, DataProtectionScope.CurrentUser));
}

static class Startup
{
    const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run", Name = "PostTimetable";
    public static bool On
    {
        get { using var k = Registry.CurrentUser.OpenSubKey(Key); return k?.GetValue(Name) is string s && s.Contains(Environment.ProcessPath!, StringComparison.OrdinalIgnoreCase); }
        set { using var k = Registry.CurrentUser.CreateSubKey(Key); if (value) k.SetValue(Name, $"\"{Environment.ProcessPath}\" --background"); else k.DeleteValue(Name, false); }
    }
}

static class Native
{
    public static void Reveal(string file)
    {
        if (File.Exists(file)) Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{file}\"") { UseShellExecute = false });
        else throw new UserError($"The file isn't at {file} any more.");
    }

    [Flags] enum Execution : uint { Continuous = 0x80000000, SystemRequired = 1 }
    [DllImport("kernel32.dll")] static extern uint SetThreadExecutionState(uint flags);
    /// <summary>Keeps the computer from going to sleep in the middle of an upload.</summary>
    public static void StayAwake(bool on) => SetThreadExecutionState((uint)(on ? Execution.Continuous | Execution.SystemRequired : Execution.Continuous));

    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr window, int what, in int value, int size);
    /// <summary>Round corners on Windows 11. Older versions ignore this.</summary>
    public static void DressAlert(Window w)
    {
        // Alerts are small and must always show, whatever the graphics driver does.
        if (HwndSource.FromHwnd(new WindowInteropHelper(w).Handle)?.CompositionTarget is { } target) target.RenderMode = RenderMode.SoftwareOnly;
        try { DwmSetWindowAttribute(new WindowInteropHelper(w).Handle, 33, 2, sizeof(int)); }
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException) { }
    }

    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr bitmap); }
    [StructLayout(LayoutKind.Sequential)] struct SIZE { public int W, H; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = true)]
    static extern int SHCreateItemFromParsingName(string path, IntPtr context, in Guid id, [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory? item);
    [DllImport("gdi32.dll")] [return: MarshalAs(UnmanagedType.Bool)] static extern bool DeleteObject(IntPtr o);

    /// <summary>The picture Explorer would show for a video.</summary>
    public static BitmapSource? VideoPicture(string file)
    {
        try
        {
            if (SHCreateItemFromParsingName(file, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out var item) != 0 || item is null) return null;
            const int ThumbnailOnly = 8, BiggerOk = 1;
            if (item.GetImage(new SIZE { W = 320, H = 320 }, ThumbnailOnly | BiggerOk, out var h) != 0 || h == IntPtr.Zero) return null;
            try { var b = Imaging.CreateBitmapSourceFromHBitmap(h, IntPtr.Zero, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions()); b.Freeze(); return b; }
            finally { DeleteObject(h); }
        }
        catch (Exception e) when (e is COMException or InvalidCastException or EntryPointNotFoundException or DllNotFoundException) { return null; }
    }
}

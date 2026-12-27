using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class ScriblersBench
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct Point { public int X, Y; }

    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window, int x, int y, int width, int height, bool repaint);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr FindWindow(string className, string windowName);

    // Drop the toolbar/sidebar and sample the same editor region on every frame.
    public static byte[] Capture(IntPtr window)
    {
        Rect rect;
        Point point = new Point();
        if (!GetClientRect(window, out rect) || !ClientToScreen(window, ref point))
            throw new InvalidOperationException("The editor window is unavailable.");
        int width = rect.Right - rect.Left;
        int height = rect.Bottom - rect.Top;
        int x = width * 36 / 100;
        int y = height * 12 / 100;
        int sampleWidth = Math.Min(380, width - x - 30);
        int sampleHeight = Math.Min(460, height * 3 / 4);
        if (sampleWidth < 200 || sampleHeight < 120)
            throw new InvalidOperationException("The editor window is too small.");
        using (var bitmap = new Bitmap(sampleWidth, sampleHeight, PixelFormat.Format32bppArgb))
        {
            using (var graphics = Graphics.FromImage(bitmap))
                graphics.CopyFromScreen(point.X + x, point.Y + y, 0, 0, bitmap.Size);
            var data = bitmap.LockBits(new Rectangle(0, 0, sampleWidth, sampleHeight),
                                       ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                var raw = new byte[data.Stride * sampleHeight];
                Marshal.Copy(data.Scan0, raw, 0, raw.Length);
                var gray = new byte[sampleWidth * sampleHeight];
                for (int row = 0; row < sampleHeight; row++)
                    for (int col = 0; col < sampleWidth; col++)
                    {
                        int offset = row * data.Stride + col * 4;
                        gray[row * sampleWidth + col] = (byte)((raw[offset] + raw[offset + 1] + raw[offset + 2]) / 3);
                    }
                return gray;
            }
            finally { bitmap.UnlockBits(data); }
        }
    }

    public static int Differences(byte[] first, byte[] second)
    {
        if (first.Length != second.Length)
            throw new InvalidOperationException("The editor window changed size.");
        int changed = 0;
        for (int i = 0; i < first.Length; i++)
            if (Math.Abs(first[i] - second[i]) >= 35) changed++;
        return changed;
    }

    public static int Ink(byte[] frame)
    {
        int edges = 0;
        for (int i = 1; i < frame.Length; i++)
            if (Math.Abs(frame[i] - frame[i - 1]) >= 55) edges++;
        return edges;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint count, Input[] inputs, int size);
    [StructLayout(LayoutKind.Sequential)]
    private struct Keyboard { public ushort Key, Scan; public uint Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Mouse { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
    [StructLayout(LayoutKind.Explicit)]
    private struct Payload { [FieldOffset(0)] public Keyboard Keyboard; [FieldOffset(0)] public Mouse Mouse; }
    [StructLayout(LayoutKind.Sequential)]
    private struct Input { public uint Type; public Payload Payload; }

    public static void Key(IntPtr window, ushort key, bool released)
    {
        if (GetForegroundWindow() != window)
            throw new InvalidOperationException("The benchmark editor lost keyboard focus.");
        var input = new Input { Type = 1 };
        input.Payload.Keyboard.Key = key;
        input.Payload.Keyboard.Flags = (released ? 2u : 0u) | (key >= 0x21 && key <= 0x28 ? 1u : 0u);
        if (SendInput(1, new[] { input }, Marshal.SizeOf(typeof(Input))) != 1)
            throw new InvalidOperationException("Windows rejected benchmark keyboard input.");
    }
}

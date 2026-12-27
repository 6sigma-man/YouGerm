# Enumerate RT_GROUP_ICON / RT_ICON resources inside a PE file (P/Invoke), to see what icon NSIS really embedded.
$src = @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class PeIcon {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr LoadLibraryExW(string f, IntPtr h, uint flags);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr FindResourceExW(IntPtr h, IntPtr t, IntPtr n, ushort lang);
  [DllImport("kernel32.dll")] static extern IntPtr LoadResource(IntPtr h, IntPtr res);
  [DllImport("kernel32.dll")] static extern uint SizeofResource(IntPtr h, IntPtr res);
  [DllImport("kernel32.dll")] static extern bool FreeLibrary(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr EnumResourceTypesW(IntPtr h, EnumResTypeProc cb, IntPtr par);
  [DllImport("kernel32.dll")] static extern IntPtr EnumResourceNamesW(IntPtr h, IntPtr t, EnumResNameProc cb, IntPtr par);
  delegate bool EnumResTypeProc(IntPtr h, IntPtr t, IntPtr par);
  delegate bool EnumResNameProc(IntPtr h, IntPtr t, IntPtr n, IntPtr par);
  [StructLayout(LayoutKind.Sequential, Pack=2)] struct GRPICONDIR { ushort id; ushort n; ushort w; ushort h; ushort c; ushort r; uint bytes; uint off; }
  const uint LOAD_LIBRARY_AS_DATAFILE = 0x02;
  static StringBuilder sb;
  static IntPtr RT_GROUP_ICON = new IntPtr(14);
  static IntPtr RT_ICON = new IntPtr(3);
  public static string Inspect(string path) {
    sb = new StringBuilder();
    IntPtr h = LoadLibraryExW(path, IntPtr.Zero, LOAD_LIBRARY_AS_DATAFILE);
    if (h == IntPtr.Zero) return "LoadLibraryEx failed: " + Marshal.GetLastWin32Error();
    EnumResourceNamesW(h, RT_GROUP_ICON, CbGroup, IntPtr.Zero);
    EnumResourceNamesW(h, RT_ICON, CbIcon, IntPtr.Zero);
    FreeLibrary(h);
    return sb.ToString();
  }
  static bool CbGroup(IntPtr h, IntPtr t, IntPtr n, IntPtr par) {
    int id = (int)n;
    IntPtr res = FindResourceExW(h, t, n, 0);
    uint size = res == IntPtr.Zero ? 0 : SizeofResource(h, res);
    sb.AppendLine("GROUP_ICON id=" + id + " size=" + size);
    if (res != IntPtr.Zero) {
      IntPtr data = LoadResource(h, res);
      byte[] buf = new byte[size];
      Marshal.Copy(data, buf, 0, (int)size);
      // GRPICONDIR header: id(2) count(2) then entries of 14 bytes: w,h,c,r,planes,bits,size,offset
      int count = BitConverter.ToUInt16(buf, 2);
      for (int i = 0; i < count; i++) {
        int o = 6 + i * 14;
        int w = buf[o] == 0 ? 256 : buf[o]; int hh = buf[o+1] == 0 ? 256 : buf[o+1];
        uint bytesZ = BitConverter.ToUInt32(buf, o + 8);
        sb.AppendLine("   frame " + w + "x" + hh + " " + bytesZ + "B");
      }
    }
    return true;
  }
  static bool CbIcon(IntPtr h, IntPtr t, IntPtr n, IntPtr par) {
    IntPtr res = FindResourceExW(h, t, n, 0);
    uint size = res == IntPtr.Zero ? 0 : SizeofResource(h, res);
    bool png = false;
    if (res != IntPtr.Zero) {
      IntPtr data = LoadResource(h, res);
      byte[] b = new byte[4]; Marshal.Copy(data, b, 0, 4);
      png = b[0] == 0x89 && b[1] == 0x50;
    }
    sb.AppendLine("ICON id=" + (int)n + " size=" + size + (png ? " (PNG frame)" : " (BMP frame)"));
    return true;
  }
}
"@
Add-Type -TypeDefinition $src -Language CSharp
"=== setup exe ==="
[PeIcon]::Inspect("E:\funny_project\YouGerm\app\release\YouGerm_1.0.1_x64-setup.exe")
"=== portable exe ==="
[PeIcon]::Inspect("E:\funny_project\YouGerm\app\release\YouGerm_1.0.1.exe")

param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [Parameter(Mandatory = $true)][string]$IcoPath
)

$ErrorActionPreference = "Stop"

Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Runtime.InteropServices;

public static class ExeIconEmbedder
{
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern IntPtr BeginUpdateResourceW(string pFileName, bool bDeleteExistingResources);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool UpdateResourceW(IntPtr hUpdate, IntPtr lpType, IntPtr lpName, ushort wLanguage, byte[] lpData, uint cbData);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool EndUpdateResourceW(IntPtr hUpdate, bool fDiscard);

    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);

    private static readonly IntPtr RT_ICON = new IntPtr(3);
    private static readonly IntPtr RT_GROUP_ICON = new IntPtr(14);
    private const ushort LANG_NEUTRAL = 0;

    public static void Embed(string exePath, string icoPath)
    {
        byte[] ico = File.ReadAllBytes(icoPath);
        if (ico.Length < 6) throw new InvalidDataException("Invalid ICO file");
        ushort reserved = BitConverter.ToUInt16(ico, 0);
        ushort type = BitConverter.ToUInt16(ico, 2);
        ushort count = BitConverter.ToUInt16(ico, 4);
        if (reserved != 0 || type != 1 || count == 0)
            throw new InvalidDataException("Unsupported ICO header");

        IntPtr handle = BeginUpdateResourceW(exePath, false);
        if (handle == IntPtr.Zero)
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "BeginUpdateResourceW failed");

        bool committed = false;
        try
        {
            using (var groupStream = new MemoryStream())
            using (var bw = new BinaryWriter(groupStream))
            {
                bw.Write((ushort)0);
                bw.Write((ushort)1);
                bw.Write(count);

                for (int i = 0; i < count; i++)
                {
                    int entryOffset = 6 + i * 16;
                    byte width = ico[entryOffset];
                    byte height = ico[entryOffset + 1];
                    byte colorCount = ico[entryOffset + 2];
                    byte resv = ico[entryOffset + 3];
                    ushort planes = BitConverter.ToUInt16(ico, entryOffset + 4);
                    ushort bitCount = BitConverter.ToUInt16(ico, entryOffset + 6);
                    uint bytesInRes = BitConverter.ToUInt32(ico, entryOffset + 8);
                    uint imageOffset = BitConverter.ToUInt32(ico, entryOffset + 12);

                    byte[] iconData = new byte[bytesInRes];
                    Array.Copy(ico, (int)imageOffset, iconData, 0, (int)bytesInRes);

                    ushort iconId = (ushort)(i + 1);
                    if (!UpdateResourceW(handle, RT_ICON, new IntPtr(iconId), LANG_NEUTRAL, iconData, bytesInRes))
                        throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "UpdateResourceW RT_ICON failed");

                    bw.Write(width);
                    bw.Write(height);
                    bw.Write(colorCount);
                    bw.Write(resv);
                    bw.Write(planes);
                    bw.Write(bitCount);
                    bw.Write(bytesInRes);
                    bw.Write(iconId);
                }
                bw.Flush();
                byte[] groupBytes = groupStream.ToArray();
                if (!UpdateResourceW(handle, RT_GROUP_ICON, new IntPtr(1), LANG_NEUTRAL, groupBytes, (uint)groupBytes.Length))
                    throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "UpdateResourceW RT_GROUP_ICON failed");
            }

            if (!EndUpdateResourceW(handle, false))
                throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error(), "EndUpdateResourceW failed");
            committed = true;
        }
        finally
        {
            if (!committed) EndUpdateResourceW(handle, true);
        }

        // Notify Windows Explorer to refresh cached EXE icons
        SHChangeNotify(0x08000000, 0x0000, IntPtr.Zero, IntPtr.Zero);
    }
}
"@

$resolvedExe = (Resolve-Path -LiteralPath $ExePath).Path
$resolvedIco = (Resolve-Path -LiteralPath $IcoPath).Path
[ExeIconEmbedder]::Embed($resolvedExe, $resolvedIco)
Write-Host "Embedded icon into: $resolvedExe"

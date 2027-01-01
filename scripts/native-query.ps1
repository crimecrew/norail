param([int]$TargetProcessId = 0)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class BarProbe {
 [StructLayout(LayoutKind.Sequential)] public struct R {public int left,top,right,bottom;}
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out R r);
 [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr h,int index);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action,uint param,out R r,uint flags);
 public delegate bool EnumProc(IntPtr hwnd,IntPtr data);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc proc,IntPtr data);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,System.Text.StringBuilder text,int max);
 [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h,int attr,out int value,int size);
}
'@
$work=New-Object BarProbe+R
[void][BarProbe]::SystemParametersInfo(48,0,[ref]$work,0)
$windows=New-Object System.Collections.ArrayList
[BarProbe+EnumProc]$callback={param($hwnd,$extra)
 $taskPid=0
 [void][BarProbe]::GetWindowThreadProcessId($hwnd,[ref]$taskPid)
 if($taskPid -eq $TargetProcessId){
  $r=New-Object BarProbe+R
  [void][BarProbe]::GetWindowRect($hwnd,[ref]$r)
  $title=New-Object System.Text.StringBuilder 256
  [void][BarProbe]::GetWindowText($hwnd,$title,256)
  $cloaked=0
  [void][BarProbe]::DwmGetWindowAttribute($hwnd,14,[ref]$cloaked,4)
  [void]$windows.Add(@{rect=$r;cloaked=$cloaked;title=$title.ToString();extended=[BarProbe]::GetWindowLongPtr($hwnd,-20).ToInt64();style=[BarProbe]::GetWindowLongPtr($hwnd,-16).ToInt64()})
 }
 return $true
}
[void][BarProbe]::EnumWindows($callback,[IntPtr]::Zero)
$bar=$windows|Where-Object {($_.rect.right-$_.rect.left) -gt 1000}|Select-Object -First 1
$popup=$windows|Where-Object {($_.rect.right-$_.rect.left) -eq 352}|Select-Object -First 1
@{work=$work;bar=$bar.rect;popup=$popup.rect;extended=$bar.extended;style=$bar.style;windows=@($windows)}|ConvertTo-Json -Depth 4 -Compress

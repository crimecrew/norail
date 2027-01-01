param([string]$Action='State',[int]$AppPid=0,[int]$Key=32,[int]$Modifiers=1)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class LauncherProbe {
 [StructLayout(LayoutKind.Sequential)] public struct R {public int left,top,right,bottom;}
 public delegate bool EnumProc(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f,IntPtr p);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder text,int max);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out R r);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr h,int index);
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr CreateWindowEx(uint ex,string cls,string title,uint style,int x,int y,int w,int h,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
 [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h,int id,uint mods,uint key);
 [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h,int id);
 public static IntPtr Find(int pid,bool launcher) {
  IntPtr found=IntPtr.Zero;EnumWindows((h,p)=>{uint owner;GetWindowThreadProcessId(h,out owner);var s=new StringBuilder(256);GetWindowText(h,s,256);R r;GetWindowRect(h,out r);if(owner==pid && (launcher?s.ToString().Contains("Поиск"):r.bottom-r.top<=128 && r.right-r.left>500)) found=h;return true;},IntPtr.Zero);return found;
 }
 public static void Key(int key,bool up){keybd_event((byte)key,0,up?2u:0u,UIntPtr.Zero);}
 public static void Combo(int key,int mods){int[] keys={0x12,0x11,0x10,0x5B};for(int i=0;i<4;i++)if((mods&(1<<i))!=0)Key(keys[i],false);Key(key,false);System.Threading.Thread.Sleep(35);Key(key,true);for(int i=3;i>=0;i--)if((mods&(1<<i))!=0)Key(keys[i],true);}
 public static void Focus(IntPtr h){Key(0x12,false);SetForegroundWindow(h);Key(0x12,true);}
}
'@
$taskWindow=[LauncherProbe]::Find($AppPid,$true)
switch($Action){
 'Hotkey' {$taskExpected=-not [LauncherProbe]::IsWindowVisible($taskWindow);[LauncherProbe]::Combo($Key,$Modifiers);for($taskTry=0;$taskTry -lt 30;$taskTry++){Start-Sleep -Milliseconds 50;if([LauncherProbe]::IsWindowVisible($taskWindow) -eq $taskExpected){break}}}
 'Escape' {[LauncherProbe]::Combo(27,0);Start-Sleep -Milliseconds 200}
 'Outside' {[void][LauncherProbe]::SetCursorPos(20,800);[LauncherProbe]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[LauncherProbe]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 200}
 'FocusLoss' {
  $taskFixture=[LauncherProbe]::CreateWindowEx(0,'STATIC','NORAIL focus fixture',0x10CF0000,50,600,300,200,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero)
  try {[LauncherProbe]::Focus($taskFixture);Start-Sleep -Milliseconds 700;if([LauncherProbe]::IsWindowVisible($taskWindow)){throw 'Focus loss did not dismiss launcher'}}finally{[void][LauncherProbe]::DestroyWindow($taskFixture)}
 }
 'Fullscreen' {
  $taskFixture=[LauncherProbe]::CreateWindowEx(0,'STATIC','NORAIL fullscreen fixture',([uint32]2415919104),0,0,[LauncherProbe]::GetSystemMetrics(0),[LauncherProbe]::GetSystemMetrics(1),[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero)
  try {
   [LauncherProbe]::Focus($taskFixture);Start-Sleep -Milliseconds 700
   if([LauncherProbe]::GetForegroundWindow() -ne $taskFixture){throw 'Fullscreen fixture did not receive focus'}
   if([LauncherProbe]::IsWindowVisible($taskWindow)){throw 'Launcher remained visible during game transition'}
   [LauncherProbe]::Combo($Key,$Modifiers);Start-Sleep -Milliseconds 350
   if([LauncherProbe]::IsWindowVisible($taskWindow)){throw 'Launcher opened over fullscreen'}
   if([LauncherProbe]::GetForegroundWindow() -ne $taskFixture){throw 'Fullscreen hotkey stole focus'}
  }finally{[void][LauncherProbe]::DestroyWindow($taskFixture)}
  Start-Sleep -Milliseconds 500
  if([LauncherProbe]::IsWindowVisible($taskWindow)){throw 'Launcher automatically restored'}
 }
 'Available' {$taskFree=[LauncherProbe]::RegisterHotKey([IntPtr]::Zero,0x6e01,$Modifiers,$Key);if($taskFree){[void][LauncherProbe]::UnregisterHotKey([IntPtr]::Zero,0x6e01)};@{available=$taskFree}|ConvertTo-Json -Compress;exit}
}
$taskRect=New-Object LauncherProbe+R
[void][LauncherProbe]::GetWindowRect($taskWindow,[ref]$taskRect)
@{handle=$taskWindow.ToInt64();visible=[LauncherProbe]::IsWindowVisible($taskWindow);foreground=[LauncherProbe]::GetForegroundWindow().ToInt64();rect=$taskRect;style=[LauncherProbe]::GetWindowLongPtr($taskWindow,-16).ToInt64();extended=[LauncherProbe]::GetWindowLongPtr($taskWindow,-20).ToInt64()}|ConvertTo-Json -Compress

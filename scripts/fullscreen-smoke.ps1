param([Parameter(Mandatory=$true)][int]$TaskAppPid)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class FullscreenProbe {
 [UnmanagedFunctionPointer(CallingConvention.Winapi)] public delegate IntPtr WindowProc(IntPtr h,uint msg,IntPtr w,IntPtr l);
 [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] public struct WindowClass {public uint style;public WindowProc proc;public int clsExtra,windowExtra;public IntPtr instance,icon,cursor,brush;public string menuName,className;}
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern ushort RegisterClass(ref WindowClass cls);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr DefWindowProc(IntPtr h,uint msg,IntPtr w,IntPtr l);
 static WindowProc procedure=DefWindowProc;
 public static IntPtr Overlay(string name,R rect){
  var cls=new WindowClass{proc=procedure,className=name};RegisterClass(ref cls);
  return CreateWindowEx(0,name,"NORAIL shell overlay fixture",0x90000000u,rect.left,rect.top,rect.right-rect.left,rect.bottom-rect.top,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
 }
 [StructLayout(LayoutKind.Sequential)] public struct R {public int left,top,right,bottom;}
 public delegate bool EnumProc(IntPtr window,IntPtr data);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback,IntPtr data);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window,out R rect);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action,uint param,out R rect,uint flags);
 [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr CreateWindowEx(uint ex,string cls,string title,uint style,int x,int y,int w,int h,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
 [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr window);
 [DllImport("user32.dll")] public static extern IntPtr SetWindowLongPtr(IntPtr window,int index,IntPtr value);
 [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtr(IntPtr window,int index);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr window,System.Text.StringBuilder text,int length);
 [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window,int attribute,out R rect,int size);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window,IntPtr after,int x,int y,int w,int h,uint flags);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window,int show);
 public static IntPtr FindBar(int pid) {
  IntPtr result=IntPtr.Zero;
  EnumWindows((window,data)=>{uint owner;GetWindowThreadProcessId(window,out owner);R r;GetWindowRect(window,out r);
   if(owner==pid && r.right-r.left>=300 && r.bottom-r.top>=32 && r.bottom-r.top<=128) result=window;
   return true;
  },IntPtr.Zero);
  return result;
 }
 public static IntPtr FindControls(int pid) {
  IntPtr result=IntPtr.Zero;
  EnumWindows((window,data)=>{uint owner;GetWindowThreadProcessId(window,out owner);R r;GetWindowRect(window,out r);
   var title=new System.Text.StringBuilder(256);GetWindowText(window,title,256);
   if(owner==pid && title.ToString().StartsWith("NORAIL") && r.right-r.left>=320 && r.bottom-r.top>128 && r.bottom-r.top<=500) result=window;
   return true;
  },IntPtr.Zero);
  return result;
 }
 public static void Focus(IntPtr window) {
  keybd_event(0x12,0,0,UIntPtr.Zero);
  SetForegroundWindow(window);
  keybd_event(0x12,0,2,UIntPtr.Zero);
 }
 public static void Key(byte key,bool up){keybd_event(key,0,up?2u:0u,UIntPtr.Zero);}
 public static void Mode(IntPtr window,bool borderless,R rect) {
  uint style=borderless?0x90000000u:0x10CF0000u;
  ShowWindow(window,9);
  SetWindowLongPtr(window,-16,new IntPtr(unchecked((int)style)));
  SetWindowPos(window,IntPtr.Zero,rect.left,rect.top,rect.right-rect.left,rect.bottom-rect.top,0x60);
  Focus(window);
 }
 public static R Work(){R r;SystemParametersInfo(48,0,out r,0);return r;}
 public static R Rect(int x,int y,int right,int bottom){return new R{left=x,top=y,right=right,bottom=bottom};}
 public static string Inspect(){
  IntPtr h=GetForegroundWindow();R r,frame;GetWindowRect(h,out r);DwmGetWindowAttribute(h,9,out frame,16);
  var text=new System.Text.StringBuilder(256);GetWindowText(h,text,256);
  return String.Format("foreground={0} title={1} rect={2},{3},{4},{5} frame={6},{7},{8},{9} style={10:X}",h,text,r.left,r.top,r.right,r.bottom,frame.left,frame.top,frame.right,frame.bottom,GetWindowLongPtr(h,-16).ToInt64());
 }
}
'@
$taskBar=[FullscreenProbe]::FindBar($TaskAppPid)
if($taskBar -eq [IntPtr]::Zero){throw 'Bar not found'}
$taskControls=[FullscreenProbe]::FindControls($TaskAppPid)
if($taskControls -eq [IntPtr]::Zero){throw 'Controls not found'}
$taskPrevious=[FullscreenProbe]::GetForegroundWindow()
$taskInitialWork=[FullscreenProbe]::Work()
$taskConfig=Join-Path (Split-Path $PSScriptRoot -Parent) 'out/release/config.json'
$taskConfigBytes=[IO.File]::ReadAllBytes($taskConfig)
$taskOriginalConfig=[Text.Encoding]::UTF8.GetString($taskConfigBytes)|ConvertFrom-Json
$taskFixture=[IntPtr]::Zero
$taskNormal=[IntPtr]::Zero
$taskChecks=New-Object System.Collections.ArrayList
function Wait-Bar([bool]$visible,[string]$label){
 for($taskAttempt=0;$taskAttempt -lt 60;$taskAttempt++){
  if([FullscreenProbe]::IsWindowVisible($taskBar) -eq $visible){
   if($visible -and ([FullscreenProbe]::GetWindowLongPtr($taskBar,-20).ToInt64() -band 8) -eq 0){throw 'Restored bar lost HWND_TOPMOST'}
   if(-not $visible -and [FullscreenProbe]::IsWindowVisible($taskControls)){throw 'Controls stayed visible over fullscreen window'}
   [void]$taskChecks.Add($label);return
  }
  Start-Sleep -Milliseconds 50
 }
 throw ('Failed: '+$label+'; '+[FullscreenProbe]::Inspect())
}
function Set-TestConfig($config){
 [IO.File]::WriteAllText($taskConfig,($config|ConvertTo-Json -Depth 8),(New-Object Text.UTF8Encoding($false)))
 Start-Sleep -Milliseconds 700
}
function Control-Action([string]$action,[bool]$visible){
 Write-Output ('CONTROL_ACTION:'+ $action)
 [void][Console]::ReadLine()
 for($taskAttempt=0;$taskAttempt -lt 60;$taskAttempt++){
  if([FullscreenProbe]::IsWindowVisible($taskControls) -eq $visible){
   [void]$taskChecks.Add('controls: '+$action);return
  }
  Start-Sleep -Milliseconds 50
 }
 throw ('Controls visibility did not match IPC action: '+$action)
}
try {
 $taskFixture=[FullscreenProbe]::CreateWindowEx(0,'STATIC','NORAIL fullscreen regression fixture',0x10CF0000,200,120,800,600,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero)
 if($taskFixture -eq [IntPtr]::Zero){throw 'Fixture creation failed'}
 [FullscreenProbe]::Focus($taskFixture)
 Wait-Bar $true 'ordinary window: bar stays visible'
 $taskInitialWork=[FullscreenProbe]::Work()
 Control-Action 'open' $true
 Control-Action 'toggle closed' $false
 Control-Action 'reopen' $true
 Control-Action 'close command' $false
 Control-Action 'open before fullscreen' $true
 [FullscreenProbe]::Focus($taskFixture)
 [void][FullscreenProbe]::ShowWindow($taskFixture,3)
 [FullscreenProbe]::Focus($taskFixture)
 Start-Sleep -Milliseconds 700
 if(-not [FullscreenProbe]::IsWindowVisible($taskBar)){throw 'Ordinary maximized window incorrectly hid bar'}
 [void]$taskChecks.Add('ordinary maximized window: bar stays visible')

 $taskMonitor=[FullscreenProbe]::Rect(0,0,[FullscreenProbe]::GetSystemMetrics(0),[FullscreenProbe]::GetSystemMetrics(1))
 [FullscreenProbe]::Mode($taskFixture,$true,$taskMonitor)
 Wait-Bar $false 'fullscreen borderless window: bar hides'
 if([FullscreenProbe]::GetForegroundWindow() -ne $taskFixture){throw 'Hiding bar changed foreground window'}
 for($taskAttempt=0;$taskAttempt -lt 60 -and $taskOriginalConfig.reserveAppBar -and [FullscreenProbe]::Work().top -ge $taskInitialWork.top;$taskAttempt++){Start-Sleep -Milliseconds 50}
 if([FullscreenProbe]::Work().top -ge $taskInitialWork.top -and $taskOriginalConfig.reserveAppBar){throw ('AppBar reservation was not released: before='+$taskInitialWork.top+' after='+[FullscreenProbe]::Work().top)}
 [void]$taskChecks.Add('fullscreen: AppBar reservation released')
 Control-Action 'blocked over fullscreen' $false

 $taskNormal=[FullscreenProbe]::CreateWindowEx(0,'STATIC','NORAIL normal regression fixture',0x10CF0000,260,180,700,500,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero,[IntPtr]::Zero)
 [FullscreenProbe]::Focus($taskNormal)
 Wait-Bar $true 'switch to ordinary window: bar returns'
 if([FullscreenProbe]::GetForegroundWindow() -ne $taskNormal){throw 'Restoring bar stole foreground focus'}
 if([FullscreenProbe]::IsWindowVisible($taskControls)){throw 'Controls reopened automatically after fullscreen'}
 Start-Sleep -Milliseconds 200
 if([FullscreenProbe]::Work().top -ne $taskInitialWork.top){throw 'AppBar reservation was not restored'}

 [FullscreenProbe]::Mode($taskFixture,$true,$taskInitialWork)
 Wait-Bar $false 'borderless work-area-sized game: bar hides'
 for($taskSample=0;$taskSample -lt 24;$taskSample++){
  Start-Sleep -Milliseconds 75
  if([FullscreenProbe]::IsWindowVisible($taskBar)){throw 'Bar flickered after releasing AppBar'}
 }
 [void]$taskChecks.Add('borderless work-area window: stable hidden state across multiple system polls')
 $taskConfigChange=[Text.Encoding]::UTF8.GetString($taskConfigBytes)|ConvertFrom-Json
 $taskConfigChange.matrixDensity=1+($taskOriginalConfig.matrixDensity % 3)
 Set-TestConfig $taskConfigChange
 if([FullscreenProbe]::IsWindowVisible($taskBar)){throw 'Config reload revealed bar over game'}
 [void]$taskChecks.Add('config reload while fullscreen: bar stays hidden')
 [IO.File]::WriteAllBytes($taskConfig,$taskConfigBytes)

 [FullscreenProbe]::Mode($taskFixture,$false,[FullscreenProbe]::Rect(200,120,1000,720))
 Wait-Bar $true 'resize back to windowed mode: bar returns'
 [FullscreenProbe]::Mode($taskFixture,$true,$taskMonitor)
 Wait-Bar $false 're-enter fullscreen: bar hides again'
 [void][FullscreenProbe]::ShowWindow($taskFixture,6)
 [FullscreenProbe]::Focus($taskNormal)
 Wait-Bar $true 'minimize fullscreen game: bar returns'

 $taskConfigChange.reserveAppBar=$false
 Set-TestConfig $taskConfigChange
 $taskUnreservedWork=[FullscreenProbe]::Work()
 [FullscreenProbe]::Mode($taskFixture,$true,$taskMonitor)
 Wait-Bar $false 'reserveAppBar=false: fullscreen still hides bar'
 [FullscreenProbe]::Focus($taskNormal)
 Wait-Bar $true 'reserveAppBar=false: switching back shows bar'
 if([FullscreenProbe]::Work().top -ne $taskUnreservedWork.top){throw 'Restoring visibility re-enabled disabled AppBar'}
 [void]$taskChecks.Add('disabled AppBar preference survives fullscreen round trip')
 foreach($taskClass in @('XamlExplorerHostIslandWindow','MultitaskingViewFrame','ForegroundStaging','Windows.UI.Core.CoreWindow','TaskSwitcherWnd','Shell_TrayWnd','Shell_SecondaryTrayWnd','Progman','WorkerW')){
  $taskOverlay=[FullscreenProbe]::Overlay($taskClass,$taskMonitor)
  try{
   if($taskOverlay -eq [IntPtr]::Zero){throw ('Cannot create overlay fixture: '+$taskClass)}
   [FullscreenProbe]::Focus($taskOverlay)
   Start-Sleep -Milliseconds 600
   if([FullscreenProbe]::GetForegroundWindow() -ne $taskOverlay){throw ('Overlay not foreground: '+$taskClass)}
   Wait-Bar $true ('excluded shell overlay: '+$taskClass)
  }finally{if($taskOverlay -ne [IntPtr]::Zero){[void][FullscreenProbe]::DestroyWindow($taskOverlay)}}
 }
 [FullscreenProbe]::Focus($taskNormal)
 try{
  [FullscreenProbe]::Key(0x12,$false);[FullscreenProbe]::Key(0x09,$false);[FullscreenProbe]::Key(0x09,$true)
  Start-Sleep -Milliseconds 700
  Wait-Bar $true 'real Alt+Tab overlay: bar stays visible'
 }finally{[FullscreenProbe]::Key(0x1B,$false);[FullscreenProbe]::Key(0x1B,$true);[FullscreenProbe]::Key(0x12,$true)}
 [FullscreenProbe]::Focus($taskNormal)
 [FullscreenProbe]::Key(0x5B,$false);[FullscreenProbe]::Key(0x5B,$true)
 Start-Sleep -Milliseconds 700
 Wait-Bar $true 'real Windows Start menu: bar stays visible'
 [FullscreenProbe]::Key(0x1B,$false);[FullscreenProbe]::Key(0x1B,$true)
 [FullscreenProbe]::Focus($taskNormal)
 [FullscreenProbe]::Key(0x5B,$false);[FullscreenProbe]::Key(0x53,$false);[FullscreenProbe]::Key(0x53,$true);[FullscreenProbe]::Key(0x5B,$true)
 Start-Sleep -Milliseconds 700
 Wait-Bar $true 'real Windows Search: bar stays visible'
 [FullscreenProbe]::Key(0x1B,$false);[FullscreenProbe]::Key(0x1B,$true)
 [PSCustomObject]@{passed=$true;checks=@($taskChecks)}|ConvertTo-Json -Depth 5
}finally{
 [IO.File]::WriteAllBytes($taskConfig,$taskConfigBytes)
 if($taskFixture -ne [IntPtr]::Zero){[void][FullscreenProbe]::DestroyWindow($taskFixture)}
 if($taskNormal -ne [IntPtr]::Zero){[void][FullscreenProbe]::DestroyWindow($taskNormal)}
 [FullscreenProbe]::Focus($taskPrevious)
 Start-Sleep -Milliseconds 700
}

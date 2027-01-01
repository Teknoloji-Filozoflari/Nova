# GEÇİCİ: yeni konsolda PowerShell açar, tuş gönderir, ekranını okur.
param([string]$Shell)
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Con {
 [StructLayout(LayoutKind.Explicit, CharSet=CharSet.Unicode)] public struct Rec {
  [FieldOffset(0)] public ushort Type; [FieldOffset(4)] public int Down; [FieldOffset(8)] public ushort Rep;
  [FieldOffset(10)] public ushort Vk; [FieldOffset(12)] public ushort Sc; [FieldOffset(14)] public char Ch; [FieldOffset(16)] public uint Ctl; }
 [DllImport("kernel32")] static extern bool FreeConsole();
 [DllImport("kernel32")] static extern bool AttachConsole(uint pid);
 [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern IntPtr CreateFile(string n,uint a,uint s,IntPtr p,uint c,uint f,IntPtr t);
 [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern bool WriteConsoleInputW(IntPtr h,Rec[] r,uint n,out uint w);
 [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern bool ReadConsoleOutputCharacterW(IntPtr h,StringBuilder b,uint n,uint c,out uint r);
 [DllImport("kernel32")] static extern bool GetNumberOfConsoleInputEvents(IntPtr h,out uint n);
 [DllImport("kernel32")] static extern bool GetConsoleMode(IntPtr h,out uint n);
 [DllImport("user32",CharSet=CharSet.Unicode)] static extern short VkKeyScanW(char c);
 [StructLayout(LayoutKind.Sequential)] public struct Info { public short W,H,X,Y; public ushort A; public short L,T,R,B,MW,MH; }
 [DllImport("kernel32")] static extern bool GetConsoleScreenBufferInfo(IntPtr h,out Info i);
 static IntPtr Open(string n){ return CreateFile(n,0xC0000000,3,IntPtr.Zero,3,0,IntPtr.Zero); }
 public static string Keys(uint pid,string s){ FreeConsole(); if(!AttachConsole(pid)) return "bağlanamadı "+Marshal.GetLastWin32Error();
  var h=Open("CONIN$"); foreach(char c in s){ short v=VkKeyScanW(c); var r=new Rec[2]; for(int i=0;i<2;i++){ r[i].Type=1; r[i].Down=1-i; r[i].Rep=1; r[i].Ch=c; r[i].Vk=(ushort)(v&0xff); r[i].Ctl=(uint)(((v&0x100)!=0?0x10:0));
   if(c=='\a'){ r[i].Vk=0x47; r[i].Ctl=8; } if(c=='\r'){ r[i].Vk=13; r[i].Ctl=0; } } uint w; if(!WriteConsoleInputW(h,r,2,out w)||w!=2) return "yazılamadı "+Marshal.GetLastWin32Error();} uint left=1; var sw=System.Diagnostics.Stopwatch.StartNew(); while(left>0 && sw.ElapsedMilliseconds<30000){ GetNumberOfConsoleInputEvents(h,out left); System.Threading.Thread.Sleep(5);} long ms=sw.ElapsedMilliseconds; uint m; GetConsoleMode(h,out m); FreeConsole(); return "## okundu ms "+ms+" kalan "+left+" kip "+m; }
 public static string Screen(uint pid){ FreeConsole(); if(!AttachConsole(pid)) return "bağlanamadı"; var h=Open("CONOUT$"); Info i; GetConsoleScreenBufferInfo(h,out i); var o=new StringBuilder();
  for(int y=i.T;y<=i.B;y++){ var b=new StringBuilder(i.W+1); uint r; ReadConsoleOutputCharacterW(h,b,(uint)i.W,(uint)(ushort)0|((uint)y<<16),out r); o.AppendLine(b.ToString().Substring(0,Math.Min((int)r,b.Length)).TrimEnd()); } FreeConsole(); return o.ToString(); }
}
'@

$out = @()
function Dene($ad, $komut, $argv, $tuslar) {
  $script:out += "######## $Shell / $ad"
  $p = if ($argv) { Start-Process $komut -ArgumentList $argv -PassThru } else { Start-Process $komut -PassThru }
  Start-Sleep 8
  foreach ($t in $tuslar) { $script:out += [Con]::Keys($p.Id, $t); Start-Sleep 3 }
  $script:out += [Con]::Screen($p.Id)
  Get-Process nova -ErrorAction SilentlyContinue | ForEach-Object { $script:out += "nova cpu $($_.CPU) iş parçacığı $($_.Threads.Count)" }
  Stop-Process -Id $p.Id -Force; Get-Process nova -ErrorAction SilentlyContinue | Stop-Process -Force
}
$ayar = @('-NoLogo','-NoProfile','-NoExit','-ExecutionPolicy','Bypass','-Command')
if ($env:YALNIZ) { Dene 'yalnız nova' 'nova' $null @('t','a','r'); [IO.File]::WriteAllLines("$PWD\ekran.txt", $out); exit }
if ($Shell -eq 'pwsh') {
  Dene 'yalnız nova' 'nova' $null @('t','a','r')
  New-Item bos.txt -ItemType File -Force | Out-Null
  Dene 'satırdan pick' $Shell ($ayar + '"1"') @("nova pick bos.txt`r", 'tar')
}
Dene 'ctrl+g, arama' $Shell ($ayar + '". .\tools\deneme\ayar.ps1"') @('echo BAS; ', "`a", 'tar')
Dene 'ctrl+g, seçim' $Shell ($ayar + '". .\tools\deneme\ayar.ps1"') @('echo BAS; ', "`a", 'tar', "`r", "`r")
[IO.File]::WriteAllLines("$PWD\ekran.txt", $out)

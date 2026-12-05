Option Explicit
Dim shell, folder, environment
folder = Left(WScript.ScriptFullName, InStrRev(WScript.ScriptFullName, "\") - 1)
Set shell = CreateObject("WScript.Shell")
Set environment = shell.Environment("Process")
environment("APPDATA") = folder & "\Profile"
environment("LOCALAPPDATA") = folder & "\Profile"
shell.CurrentDirectory = folder
shell.Run """" & folder & "\hex.exe" & """", 1, False

Option Explicit
Dim files, shell, folder
Set files = CreateObject("Scripting.FileSystemObject")
Set shell = CreateObject("WScript.Shell")
folder = files.GetParentFolderName(WScript.ScriptFullName)
shell.CurrentDirectory = folder
shell.Run """" & files.BuildPath(folder, "hex.exe") & """", 1, False

Option Explicit
Dim shell, folder, environment, command, argument
folder = Left(WScript.ScriptFullName, InStrRev(WScript.ScriptFullName, "\") - 1)
Set shell = CreateObject("WScript.Shell")
Set environment = shell.Environment("Process")
environment("APPDATA") = folder & "\Profile"
environment("LOCALAPPDATA") = folder & "\Profile"
environment("USERPROFILE") = folder & "\Profile"
environment("TEMP") = folder & "\Temp"
environment("TMP") = folder & "\Temp"
shell.CurrentDirectory = folder
command = QuoteArgument(folder & "\hex.exe")
For Each argument In WScript.Arguments
    command = command & " " & QuoteArgument(argument)
Next
' Shell.Run expands environment references once. Preserve literal percent signs.
environment("HEX_PORTABLE_PERCENT") = "%"
shell.Run Replace(command, "%", "%HEX_PORTABLE_PERCENT%"), 1, False

' Match Windows argv quoting, including quotes and trailing backslashes.
Function QuoteArgument(value)
    Dim result, slashes, index, character
    result = """"
    slashes = 0
    For index = 1 To Len(value)
        character = Mid(value, index, 1)
        If character = "\" Then
            slashes = slashes + 1
        ElseIf character = """" Then
            result = result & String(2 * slashes + 1, "\") & """"
            slashes = 0
        Else
            result = result & String(slashes, "\") & character
            slashes = 0
        End If
    Next
    QuoteArgument = result & String(2 * slashes, "\") & """"
End Function

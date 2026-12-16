# lazytop demo, recorded with vhs (https://github.com/charmbracelet/vhs)
# Usage: just demo

Output doc/demo.gif

Set FontFamily "Agave"
Set FontSize 14
Set Width 1400
Set Height 860
Set Theme "Rose Pine"
Set Framerate 24
Set TypingSpeed 120ms

Type "./target/release/lazytop"
Enter
# The graphs fill from the right, one sample every 500 ms.
Sleep 8s
Screenshot .tmp/demo-start.png

Down 3
Sleep 1s
Type "/sh"
Sleep 1.5s
Screenshot .tmp/demo-filter.png
Escape
Sleep 1s
Type "s"
Sleep 1.5s
Type "t"
Sleep 1.5s
Screenshot .tmp/demo-list.png
Type "t"
Type "s"
Type "s"
Type "s"
Sleep 1s
Type "k"
Sleep 1.5s
Screenshot .tmp/demo-kill.png
Type "n"
Sleep 1s
Type "q"
Sleep 500ms

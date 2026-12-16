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

Type "/ghostty"
Sleep 1.5s
Screenshot .tmp/demo-filter.png
Enter
Down 1
Up 5
Sleep 500ms
Escape
Sleep 2s
Screenshot .tmp/demo-detail.png
Type "s"
Sleep 1.5s
Type "t"
Sleep 2s
Screenshot .tmp/demo-apps.png
Type "t"
Sleep 1.5s
Screenshot .tmp/demo-list.png
Type "t"
Type "s"
Type "s"
Type "s"
Type "s"
Sleep 1s
Type "k"
Sleep 1.5s
Screenshot .tmp/demo-kill.png
Type "n"
Sleep 1s
Type "?"
Sleep 2s
Screenshot .tmp/demo-keys.png
Type "x"
Sleep 500ms
Type "3"
Type "4"
Sleep 2s
Screenshot .tmp/demo-panels.png
Type "3"
Type "4"
Sleep 1s
Type "q"
Sleep 500ms

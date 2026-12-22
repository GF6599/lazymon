# lazymon demo, recorded with vhs (https://github.com/charmbracelet/vhs)
# Usage: just demo

Output doc/demo.gif

Set FontFamily "Agave"
Set FontSize 14
Set Width 1400
Set Height 860
Set Theme "Rose Pine"
Set Framerate 24
Set TypingSpeed 120ms

# The recording is public, so lazymon runs in a container that holds staged processes only. A
# recording on the host would show its name and everything that runs on it.
Hide
Type "docker run --rm -it --init --hostname demo lazymon-demo"
Enter
Sleep 3s
Show

Type "lazymon"
Enter
# The graphs fill from the right, one sample every 500 ms.
Sleep 12s
Screenshot .tmp/demo-start.png

Type "/worker"
Sleep 1.5s
Enter
Down 1
Up 5
Sleep 500ms
Escape
Sleep 1.5s
Type "t"
Sleep 2s
Screenshot .tmp/demo-apps.png
Type "t"
Sleep 1.5s
Type "t"
Sleep 1s
Type "d"
Sleep 1.5s
Screenshot .tmp/demo-kill.png
Type "n"
Sleep 500ms

Type "1"
Sleep 1s
Type@250ms "hhhhhh"
Sleep 1.5s
Screenshot .tmp/demo-back.png
Ctrl+W
Type "j"
Sleep 1s
Type "z"
Sleep 2s
Screenshot .tmp/demo-zoom.png
Escape
Sleep 500ms
Type "x"
Sleep 1.5s
Screenshot .tmp/demo-hidden.png
Type "2"
Sleep 500ms
Escape
Sleep 500ms
Type "?"
Sleep 2.5s
Screenshot .tmp/demo-keys.png
Type "?"
Sleep 500ms

Type "T"
Sleep 1.5s
Type "T"
Sleep 1.5s
Type "T"
Sleep 1.5s
Screenshot .tmp/demo-theme.png
Type "T"
Sleep 1.5s
Type "T"
Sleep 1.5s
Type "q"
Sleep 500ms

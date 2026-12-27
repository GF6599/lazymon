# 📊 lazymon

A system monitor for the terminal. One screen shows the CPU, memory, network, disk and GPU as graphs over the last minutes, and a process tree under them that you can filter, sort, fold and end a process from. A pane beside the tree shows the selected process in depth.

![lazymon demo](doc/demo.gif)

The recording runs in a Linux container with staged processes, so its GPU panel shows `unavailable`.

## Install

On macOS, with Homebrew:

```sh
brew install gf6599/tap/lazymon
```

Each [release](https://github.com/GF6599/lazymon/releases) also carries archives for macOS and Linux, on Intel and ARM. The Linux binaries are static, so they run on any distribution.

From a clone, with Rust 1.95 or later:

```sh
cargo install --path . --locked
```

The tests run on macOS and on Linux. The GPU panel reads Apple silicon only, and shows `unavailable` on other machines.

## Usage

```sh
lazymon
```

The screen redraws every 500 ms. Each pane has a number in its title, and one pane has the keys: its number sits in a gold bracket. The bottom row names that pane and the keys that act in it, and `?` lists every key. Use `PageDown` and `PageUp` to read help on a short screen. Press `Esc` to close it.

In every pane:

| Key | Action |
|---|---|
| `1` to `7` | Go to a pane by its number. A hidden pane shows again |
| `Ctrl-w`, then `h` `j` `k` `l` | Go to the pane on that side |
| `Tab` / `Shift-Tab` | Go to the next or the previous pane |
| `z` | Give the pane the whole screen, or give it back. The zoom moves with the keys to another pane |
| `x` | Hide the pane. The top row names the hidden ones with their numbers |
| `/` | Type a filter. `Enter` keeps it, `Esc` clears it |
| `s` | Sort by the next column: cpu, gpu, mem, pid, name |
| `t` | Go to the next layout: tree, apps, list |
| `T` | Go to the next theme |
| `Esc` | End the zoom, then go back to the process list, then clear the filter |
| `q`, `Ctrl-C` | Quit |

In the process list, and in the detail pane that follows it:

| Key | Action |
|---|---|
| `j` / `k` | Move the selection a row |
| `h` / `l` | Shut or open the selected group. `h` on a shut one goes to its parent |
| `Enter` | Open or shut the selected group, or the `+N more` line |
| `gg` / `G` | Go to the first or the last row |
| `Ctrl-d` / `Ctrl-u`, `Ctrl-f` / `Ctrl-b` | Move half a page, or a page |
| `d` | End the selected process, after you answer `y` |

In the graphs:

| Key | Action |
|---|---|
| `h` / `l` | Read the graph back in time, or forward to now |
| `b` / `w` | The same in steps of 10 seconds |

The arrow keys work as `h` `j` `k` `l`, and `PageUp`, `PageDown`, `Home` and `End` move the selection too. Those keys help in a multiplexer that takes `Ctrl-b` as its prefix, such as tmux with its default keys. The mouse wheel moves the selection, and a click goes to a pane and selects the row under it. Hold `Shift` to select text in most terminals, Ghostty too.

## Themes

`T` goes through `rose-pine`, which is the default, `catppuccin-mocha`, `tokyo-night`, `gruvbox-dark` and `nord`. lazymon saves the choice in `~/.config/lazymon/config.toml`, or under `$XDG_CONFIG_HOME` when that is set:

```toml
theme = "nord"
background = "theme"  # terminal or theme. Absent: terminal
```

The terminal's own background shows behind the panels, so a transparent terminal stays transparent. `background = "theme"` paints the background of the theme in its place. Every theme is dark, so set it when your terminal has a light background. Over the terminal's background, the frames, the lines of the tree and the quiet text take stronger colours, because a bright wallpaper behind a transparent window hides the quiet ones of the theme. The bands of the groups, the labels of the bars and the line that marks a moment on a graph are painted either way.

A file with an unknown theme, an unknown background or an unknown key stops lazymon at startup with a message that names the problem.

## How it reads the machine

- **CPU.** The graph is the whole CPU, and the meters beside it are the cores. A process figure is a share of one core, so a process busy on four cores reads 400.
- **Tree layout.** Each process sits under its parent. A parent row shows the total of its group, and groups rank by that total over the last 5 seconds, so the heaviest one stays on top and one busy moment moves no row. A process or a group gets a row from 1 % of a core or of the GPU, or from 100 MB when you sort by memory. A group shows its first 5 such children, and one `+N more` line holds the sum of the others. Idle parents that lead to one busy child share its row, such as `login › zsh › btop`. `launchd` has no row, because every process descends from it. The same is true of `systemd` on Linux.
- **Apps layout.** The same tree under one header per app, named after the outermost `.app` of the program path. It joins the parts that macOS starts separately. The programs of the system share the header `macOS`, and a virtual machine has its own. Web pages of Safari run from a system path, so they count as `macOS`. An app that another app starts has a header of its own. On Linux each program without a parent in the list is an app.
- **List layout.** Each process alone. A filter always shows its matches this way, by name or pid in any case.
- **Processes of other users.** macOS hides about a quarter of the processes from a normal user, such as `WindowServer`. lazymon reads those through `ps` every 2 seconds, so their CPU moves more slowly than the rest.
- **Selection.** The top row stays selected until you move. After a move, the selection follows its process when the order or the layout changes. When the process goes quiet, the line that holds it is selected until it is busy again.
- **Detail pane.** The pane shows the totals of the selected group, then its process alone: its command line, parent, user, run time, CPU time, thread count and state, and graphs of its CPU, memory and GPU over the last 2 minutes. lazymon keeps those 2 minutes for every process, so the graphs show what they have as soon as you select a row. A wide screen puts the pane right of the tree, and a narrow one puts it under the tree when the tree keeps 10 rows. On macOS the thread count comes from `ps`. macOS hides the times and the command of some system processes, such as `launchd`, and the pane shows `-` for them.
- **Reading back.** A graph pane that you read back shows all its figures as they were at that moment, such as the meters of the cores, and the title says how long ago it was. The pane stays on the moment while new samples arrive, and the moment goes with you to another graph. The process list keeps no past, so a return to it ends the moment.
- **Disk.** On macOS the panel follows the data volume, where your files live, and not the sealed system volume at `/`.
- **GPU.** The figures come from the I/O registry through `ioreg`, which needs no root. Apple does not document those keys, so when a macOS release drops them the panel shows `unavailable` and the rest of lazymon works. The `gpu%` of a process comes from the same registry: the GPU time of its queues over the last tick. Work on several queues can overlap, so one process can pass 100. Where the registry lists no GPU clients, the column shows `-`.
- **Ending a process.** Press `d` on a process row. After you confirm with `y`, lazymon checks the start time of the selected process and asks `/bin/kill` to send SIGTERM to its pid. It refuses the request if the start time is unknown or has changed. The check and signal are separate operations. The system can reuse the pid between them, and the reported start time has one-second precision. Confirming termination of lazymon itself quits the monitor. The bottom row shows a permission refusal.
- **Names.** A process picks its own name, so lazymon shows each control character in a name as `?`. An escape sequence in a name cannot reach your terminal.

The box and braille characters look best in a terminal that draws them itself, such as Ghostty.

## Development

```sh
just check    # lint, tests, cargo-deny and the format check
just run      # run from the source tree
just demo     # record doc/demo.gif from demo.tape, with Docker, vhs and ttyd
just ship     # build a release binary and install it to ~/self-made-bin
```

`just tools` installs the cargo-deny version that the gate uses. The terminal cleanup test uses Ruby and its standard PTY library. The tests read the real machine where they can, such as the cores, the memory and this test process in the process list. The GPU parsers read recorded `ioreg` samples, because GPU load cannot be held still for a test.

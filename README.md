# 📊 lazytop

A system monitor for the terminal. One screen shows the CPU, memory, network, disk and GPU as graphs over the last minutes, and a process tree under them that you can filter, sort, fold and end a process from. A pane beside the tree shows the selected process in depth.

![lazytop demo](doc/demo.gif)

## Install

From a clone, with a Rust toolchain of 1.88 or later, because the code uses the let chains of the 2024 edition:

```sh
cargo install --path . --locked
```

lazytop is built and tested on macOS. The GPU panel reads Apple silicon only, and says so on other machines.

## Usage

```sh
lazytop
```

The screen redraws every 500 ms. The bottom row names the keys for what you are doing, and `?` lists every key.

| Key | Action |
|---|---|
| `Up` / `Down`, `PageUp` / `PageDown` | Move the selection a row, or 10 rows |
| `Home` / `End` | Go to the first or the last process |
| `/` | Type a filter. `Enter` keeps it, `Esc` clears it |
| `s` | Sort by the next column: cpu, gpu, mem, pid, name |
| `t` | Go to the next layout: tree, apps, list |
| `Enter` | Open or close the selected group, or the `+N more` line |
| `k` | End the selected process, after you answer `y` |
| `1` to `5` | Show or hide the cpu, mem, net, disk or gpu panel. The process tree takes the rows |
| Mouse | The wheel moves the selection, a click selects a row, and a click on the title of a small panel hides it. Hold `Shift` to select text in most terminals, Ghostty too |
| `q`, `Ctrl-C` | Quit |

## How it reads the machine

- **CPU.** The graph is the whole CPU, and the meters beside it are the cores. A process figure is a share of one core, so a process busy on four cores reads 400.
- **Tree layout.** Each process sits under its parent. A parent row shows the total of its group, and groups rank by that total over the last 5 seconds, so the heaviest one stays on top and one busy moment moves no row. A process or a group gets a row from 1 % of a core or of the GPU, or from 100 MB when you sort by memory. A group shows its first 5 such children, and one `+N more` line holds the sum of the others. Idle parents that lead to one busy child share its row, such as `login › zsh › btop`. `launchd` has no row, because every process descends from it.
- **Apps layout.** The same tree under one header per app, named after the outermost `.app` of the program path. It joins the parts that macOS starts separately. The programs of the system share the header `macOS`, and a virtual machine has its own. Web pages of Safari run from a system path, so they count as `macOS`.
- **List layout.** Each process alone. A filter always shows its matches this way, by name or pid in any case.
- **Processes of other users.** macOS hides about a quarter of the processes from a normal user, such as `WindowServer`. lazytop reads those through `ps` every 2 seconds, so their CPU moves more slowly than the rest.
- **Selection.** The top row stays selected until you move. After a move, the selection follows its process when the order or the layout changes. When the process goes quiet, the line that holds it is selected until it is busy again.
- **Detail pane.** The pane shows the totals of the selected group, then its process alone: its command line, parent, user, run time, CPU time, thread count and state, and graphs of its CPU, memory and GPU over the last 2 minutes. lazytop keeps those 2 minutes for every process, so the graphs show what they have as soon as you select a row. A wide screen puts the pane right of the tree, and a narrow one puts it under the tree when the tree keeps 10 rows. sysinfo gives a thread count on Linux only, so lazytop asks `ps` for the selected process. macOS hides the times and the command of some system processes, such as `launchd`, and the pane shows `-` for them.
- **Disk.** On macOS the panel follows the data volume, where your files live, and not the sealed system volume at `/`.
- **GPU.** The figures come from the I/O registry through `ioreg`, which needs no root. Apple does not document those keys, so when a macOS release drops them the panel shows `unavailable` and the rest of lazytop works. The `gpu%` of a process comes from the same registry: the GPU time of its queues over the last tick. Work on several queues can overlap, so one process can pass 100. Where the registry lists no GPU clients, the column shows `-`.
- **Ending a process.** `k` acts on the one process whose pid the row shows, never on a group. `k` and `y` send SIGTERM through `/bin/kill`. lazytop checks the start time of the process first, so it never signals a new process that took the same pid while the prompt was open. A process of another user needs more rights than lazytop has, and the bottom row shows the refusal.
- **Names.** A process picks its own name, so lazytop shows each control character in a name as `?`. An escape sequence in a name cannot reach your terminal.

The panels use the Rose Pine palette, and the box and braille characters look best in a terminal that draws them itself, such as Ghostty.

## Development

```sh
just check    # lint, tests, cargo-deny and the format check
just run      # run from the source tree
just demo     # record doc/demo.gif from demo.tape, with vhs and ttyd
```

`just tools` installs the cargo-deny version that the gate uses. The tests read the real machine where they can, such as the cores, the memory and this test process in the process list. The GPU parsers read recorded `ioreg` samples, because GPU load cannot be held still for a test.

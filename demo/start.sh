#!/bin/sh
# Starts the staged processes, then gives the terminal to a plain shell. Each one starts from a
# subshell that ends at once, so it belongs to the init process and not to this shell.
bin=/opt/demo
("$bin/web" 4 60 web-worker:62:140 web-worker:38:120 web-worker:21:110 &)
("$bin/postgres" 3 180 checkpointer:6:40 walwriter:4:30 autovacuum:12:50 &)
("$bin/encoder" 88 320 &)
("$bin/queue" 2 40 mailer:9:60 thumbnailer:27:150 reports:5:70 &)
("$bin/redis" 7 90 &)
("$bin/search" 16 260 &)
("$bin/cron" 0 8 &)
export PS1='> '
printf '\033[2J\033[H'
exec sh -i

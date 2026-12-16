require 'pty'
require 'io/console'
require 'timeout'
require 'tmpdir'

Dir.mktmpdir do |config|
  PTY.spawn({"XDG_CONFIG_HOME" => config, "TERM" => "xterm-256color"}, ARGV.fetch(0)) do |reader, _, pid|
    reader.winsize = [32, 100]
    output = "".b
    begin
      Timeout.timeout(10) do
        output << reader.readpartial(4096) until output.include?("\e[?1006h")
        Process.kill("TERM", pid)
        begin
          loop { output << reader.readpartial(4096) }
        rescue EOFError, Errno::EIO
        end
        _, status = Process.wait2(pid)
        raise "terminal cleanup missing" unless output.include?("\e[?1006l") && output.include?("\e[?1049l")
        raise "unclean exit: #{status}" unless status.success?
      end
    ensure
      begin
        if Process.waitpid(pid, Process::WNOHANG).nil?
          Process.kill("KILL", pid)
          Process.wait(pid)
        end
      rescue Errno::ECHILD
      end
    end
  end
end

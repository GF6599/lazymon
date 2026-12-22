//! A staged process for the demo recording. It holds a set amount of memory and keeps one core
//! busy for a set share of the time. The image copies this program under several names, so the
//! process list of the recording holds no real program.
//!
//! Usage: `NAME CPU_PERCENT MEMORY_MIB [CHILD:CPU_PERCENT:MEMORY_MIB]...`

use std::net::UdpSocket;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const PERIOD: Duration = Duration::from_millis(100);

/// A multicast group for private use. A packet lives for one hop, so the traffic that the network
/// graph shows stays on the network of the container.
const GROUP: &str = "239.255.0.1:9";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let percent: f64 = args[1].parse().expect("a CPU percent");
    let mebibytes: usize = args[2].parse().expect("a memory size in MiB");
    let folder = Path::new(&args[0]).parent().expect("a full program path");
    let _children: Vec<_> = args[3..]
        .iter()
        .map(|child| {
            let mut parts = child.split(':');
            let name = parts.next().expect("a child name");
            Command::new(folder.join(name))
                .args(parts)
                .spawn()
                .expect("the child starts")
        })
        .collect();
    // A page counts as used only after a write to it.
    let memory = vec![1u8; mebibytes << 20];
    let socket = UdpSocket::bind("0.0.0.0:0").expect("a UDP socket");
    let started = Instant::now();
    loop {
        let wave = 1.0 + 0.35 * (started.elapsed().as_secs_f64() / 3.0 + percent).sin();
        let busy = PERIOD.mul_f64((percent / 100.0 * wave).clamp(0.0, 1.0));
        let period = Instant::now();
        let packet = (busy.as_micros() as usize / 2).min(memory.len());
        let _ = socket.send_to(&memory[..packet], GROUP);
        while period.elapsed() < busy {
            std::hint::black_box(&memory);
        }
        std::thread::sleep(PERIOD.saturating_sub(period.elapsed()));
    }
}

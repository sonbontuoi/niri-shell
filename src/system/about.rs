use super::ask;
use niri_shell_tongue::{fill, say};

const MAKERS: [(&str, &str); 3] = [("Intel", "Intel"), ("NVIDIA", "NVIDIA"), ("Advanced Micro", "AMD")];

fn file(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default().trim().to_owned()
}

fn cards(said: &str) -> Vec<String> {
    let seen = said.lines().filter(|line| line.contains("VGA compatible") || line.contains("3D controller"));
    let card = |line: &str| {
        let name = line.split_once("controller: ")?.1.split(" (rev").next()?;
        let short = name.rsplit_once('[').map_or(name, |(_, rest)| rest.trim_end_matches(']'));
        let maker = MAKERS.iter().find(|(start, _)| name.starts_with(start)).map(|(_, maker)| *maker);
        Some(maker.filter(|maker| !short.starts_with(maker)).map_or(short.into(), |maker| format!("{maker} {short}")))
    };
    seen.filter_map(card).collect()
}

fn cpu(info: &str) -> String {
    let name = info.lines().find_map(|line| line.strip_prefix("model name")?.split_once(": ")).map_or("", |(_, n)| n);
    let short = name.split(" CPU").next().unwrap_or(name).split(" @").next().unwrap_or(name);
    short.replace("(R)", "").replace("(TM)", "")
}

fn size(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
}

fn uptime(said: &str) -> String {
    let minutes = said.split('.').next().and_then(|seconds| seconds.parse::<u64>().ok()).unwrap_or(0) / 60;
    let parts = [
        (minutes / 1440, say!("1 day"), say!("{} days")),
        (minutes / 60 % 24, say!("1 hour"), say!("{} hours")),
        (minutes % 60, say!("1 minute"), say!("{} minutes")),
    ];
    let told = parts.iter().filter(|(count, ..)| *count > 0);
    let told: Vec<String> =
        told.map(|(n, one, many)| if *n == 1 { one.to_string() } else { fill(many, &[n]) }).collect();
    if told.is_empty() { say!("Less than a minute").into() } else { told.join(", ") }
}

fn disk() -> String {
    let said = ask(&["df", "-B1", "--output=used,size", "/"]).unwrap_or_default();
    let numbers: Vec<u64> = said.split_whitespace().filter_map(|word| word.parse().ok()).collect();
    match numbers[..] {
        [used, whole] => say!("{} of {} used", size(used), size(whole)),
        _ => String::new(),
    }
}

pub type Fact = (&'static str, String);

pub fn read() -> Option<Vec<(&'static str, Vec<Fact>)>> {
    let os = file("/etc/os-release");
    let named = |key: &str| os.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
    let memory = file("/proc/meminfo").split_whitespace().nth(1).and_then(|kb| kb.parse::<u64>().ok()).unwrap_or(0);
    let maker = file("/sys/class/dmi/id/sys_vendor");
    let model = file("/sys/class/dmi/id/product_name");
    let device = vec![
        (say!("Model"), format!("{} {}", maker.split(' ').next().unwrap_or(""), model.split('_').next().unwrap_or(""))),
        (say!("Processor"), cpu(&file("/proc/cpuinfo"))),
        (say!("Graphics"), cards(&ask(&["lspci"]).unwrap_or_default()).join("\n")),
        (say!("Memory"), size(memory * 1024)),
        (say!("Disk"), disk()),
    ];
    let system = vec![
        (say!("Name"), file("/etc/hostname")),
        (say!("System"), named("PRETTY_NAME").unwrap_or_default().trim_matches('"').to_owned()),
        (say!("Kernel"), file("/proc/sys/kernel/osrelease")),
        (say!("Compositor"), ask(&["niri", "--version"]).unwrap_or_default().trim().to_owned()),
        (say!("Shell"), format!("niri-shell {}", env!("CARGO_PKG_VERSION"))),
        (say!("Running for"), uptime(&file("/proc/uptime"))),
    ];
    let told = |facts: Vec<Fact>| facts.into_iter().filter(|(_, value)| !value.trim().is_empty()).collect();
    Some(vec![(say!("Device"), told(device)), (say!("System"), told(system))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_and_sizes_are_told_simply() {
        let said = "00:02.0 VGA compatible controller: Intel Corporation CometLake-H GT2 [UHD Graphics] (rev 05)\n01:00.0 3D controller: NVIDIA Corporation TU117M [GeForce GTX 1650 Mobile / Max-Q] (rev a1)\n02:00.0 Ethernet controller: Realtek\n03:00.0 VGA compatible controller: Advanced Micro Devices, Inc. [AMD/ATI] Navi 24 [Radeon RX 6400] (rev c7)\n";
        assert_eq!(cards(said), ["Intel UHD Graphics", "NVIDIA GeForce GTX 1650 Mobile / Max-Q", "AMD Radeon RX 6400"]);
        assert_eq!(cpu("model name\t: Intel(R) Core(TM) i5-10300H CPU @ 2.50GHz\n"), "Intel Core i5-10300H");
        assert_eq!(size(16_000_000_000), "14.9 GB");
        assert_eq!(uptime("93784.55 1.0"), "1 day, 2 hours, 3 minutes");
        assert_eq!(uptime("59.0 1.0"), "Less than a minute");
    }
}

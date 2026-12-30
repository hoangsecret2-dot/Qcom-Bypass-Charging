use std::env;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::thread;
use std::time::Duration;

const CONFIG_DIR: &str = "/data/adb/qcom_bypass";
const CONFIG_PATH: &str = "/data/adb/qcom_bypass/config.conf";

const NODE_NIGHT: &str = "/sys/class/qcom-battery/night_charging";
const NODE_CAP: &str = "/sys/class/power_supply/battery/capacity";
const NODE_STATUS: &str = "/sys/class/power_supply/battery/status";
const NODE_CUR: &str = "/sys/class/power_supply/battery/current_now";
const NODE_VOLT: &str = "/sys/class/power_supply/battery/voltage_now";
const NODE_TEMP: &str = "/sys/class/power_supply/battery/temp";
const NODE_USB_ONLINE: &str = "/sys/class/power_supply/usb/online";
const NODE_SCONFIG: &str = "/sys/class/thermal/thermal_message/sconfig";

const AF_NETLINK: i32 = 16;
const SOCK_RAW: i32 = 3;
const NETLINK_KOBJECT_UEVENT: i32 = 15;
const SOL_SOCKET: i32 = 1;
const SO_RCVTIMEO: i32 = 20;

#[repr(C)]
struct SockAddrNl {
    nl_family: u16,
    nl_pad: u16,
    nl_pid: u32,
    nl_groups: u32,
}

#[repr(C)]
struct TimeVal {
    tv_sec: i64,
    tv_usec: i64,
}

extern "C" {
    fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
    fn bind(fd: i32, addr: *const SockAddrNl, len: u32) -> i32;
    fn setsockopt(
        fd: i32,
        level: i32,
        optname: i32,
        optval: *const c_void,
        optlen: u32,
    ) -> i32;
    fn recv(fd: i32, buf: *mut u8, len: usize, flags: i32) -> isize;
    fn close(fd: i32) -> i32;
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Auto,
    Bypass,
    Charge,
}

impl Mode {
    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "bypass" => Mode::Bypass,
            "charge" => Mode::Charge,
            _ => Mode::Auto,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Bypass => "bypass",
            Mode::Charge => "charge",
        }
    }

    fn next(&self) -> Self {
        match self {
            Mode::Auto => Mode::Bypass,
            Mode::Bypass => Mode::Charge,
            Mode::Charge => Mode::Auto,
        }
    }
}

#[derive(Clone, Debug)]
struct Config {
    mode: Mode,
    stop_pct: i32,
    resume_pct: i32,
    sconfig_10: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            stop_pct: 80,
            resume_pct: 70,
            sconfig_10: false,
        }
    }
}

fn read_str(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_i32(path: &str) -> Option<i32> {
    read_str(path)?.parse::<i32>().ok()
}

fn write_node_if_changed(path: &str, value: &str) {
    if !Path::new(path).exists() {
        return;
    }
    if let Some(cur) = read_str(path) {
        if cur == value {
            return;
        }
    }
    let _ = fs::write(path, value);
}

fn load_config() -> Config {
    let mut cfg = Config::default();
    if let Ok(content) = fs::read_to_string(CONFIG_PATH) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let v = v.trim();
                match k {
                    "mode" => cfg.mode = Mode::from_str(v),
                    "stop_pct" => {
                        if let Ok(n) = v.parse::<i32>() {
                            cfg.stop_pct = n.clamp(50, 95);
                        }
                    }
                    "resume_pct" => {
                        if let Ok(n) = v.parse::<i32>() {
                            cfg.resume_pct = n.clamp(40, 90);
                        }
                    }
                    "sconfig_10" => cfg.sconfig_10 = v == "1" || v.eq_ignore_ascii_case("true"),
                    _ => {}
                }
            }
        }
    }
    if cfg.resume_pct >= cfg.stop_pct {
        cfg.resume_pct = (cfg.stop_pct - 5).max(40);
    }
    cfg
}

fn save_config(cfg: &Config) -> Result<(), String> {
    fs::create_dir_all(CONFIG_DIR).map_err(|e| e.to_string())?;
    let body = format!(
        "mode={}\nstop_pct={}\nresume_pct={}\nsconfig_10={}\n",
        cfg.mode.as_str(),
        cfg.stop_pct,
        cfg.resume_pct,
        if cfg.sconfig_10 { 1 } else { 0 }
    );
    fs::write(CONFIG_PATH, body).map_err(|e| e.to_string())
}

fn is_plugged_in() -> bool {
    if let Some(online) = read_i32(NODE_USB_ONLINE) {
        return online == 1;
    }
    matches!(
        read_str(NODE_STATUS).as_deref(),
        Some("Charging") | Some("Full") | Some("Not charging")
    )
}

fn apply_once(cfg: &Config) {
    match cfg.mode {
        Mode::Bypass => {
            write_node_if_changed(NODE_NIGHT, "1");
        }
        Mode::Charge => {
            write_node_if_changed(NODE_NIGHT, "0");
        }
        Mode::Auto => {
            let cap = read_i32(NODE_CAP).unwrap_or(50);
            let plugged = is_plugged_in();
            if !plugged {
                if cap < cfg.stop_pct {
                    write_node_if_changed(NODE_NIGHT, "0");
                }
            } else if cap >= cfg.stop_pct {
                write_node_if_changed(NODE_NIGHT, "1");
            } else if cap <= cfg.resume_pct {
                write_node_if_changed(NODE_NIGHT, "0");
            }
        }
    }

    if cfg.sconfig_10 {
        write_node_if_changed(NODE_SCONFIG, "10");
    }
}

fn open_uevent_socket(timeout_sec: i64) -> Option<i32> {
    unsafe {
        let fd = socket(AF_NETLINK, SOCK_RAW, NETLINK_KOBJECT_UEVENT);
        if fd < 0 {
            return None;
        }
        let addr = SockAddrNl {
            nl_family: AF_NETLINK as u16,
            nl_pad: 0,
            nl_pid: 0,
            nl_groups: 1,
        };
        if bind(fd, &addr as *const SockAddrNl, size_of::<SockAddrNl>() as u32) < 0 {
            close(fd);
            return None;
        }
        let tv = TimeVal {
            tv_sec: timeout_sec,
            tv_usec: 0,
        };
        let _ = setsockopt(
            fd,
            SOL_SOCKET,
            SO_RCVTIMEO,
            &tv as *const TimeVal as *const c_void,
            size_of::<TimeVal>() as u32,
        );
        Some(fd)
    }
}

fn run_daemon() {
    let cfg = load_config();
    if !Path::new(CONFIG_PATH).exists() {
        let _ = save_config(&cfg);
    }
    apply_once(&cfg);

    let sock = open_uevent_socket(30);
    let mut buf = [0u8; 4096];

    loop {
        if let Some(fd) = sock {
            let n = unsafe { recv(fd, buf.as_mut_ptr(), buf.len(), 0) };
            if n > 0 {
                let slice = &buf[..n as usize];
                let is_power = slice
                    .windows(b"power_supply".len())
                    .any(|w| w == b"power_supply");
                if !is_power {
                    continue;
                }
            }
        } else {
            thread::sleep(Duration::from_secs(15));
        }

        let cfg = load_config();
        apply_once(&cfg);
    }
}

fn print_status_json() {
    let cfg = load_config();
    let cap = read_i32(NODE_CAP).unwrap_or(-1);
    let status = read_str(NODE_STATUS).unwrap_or_else(|| "Unknown".to_string());
    let cur_ua = read_i32(NODE_CUR).unwrap_or(0);
    let volt_uv = read_i32(NODE_VOLT).unwrap_or(0);
    let temp_deci = read_i32(NODE_TEMP).unwrap_or(0);
    let night = read_i32(NODE_NIGHT).unwrap_or(-1);
    let sconfig = read_str(NODE_SCONFIG).unwrap_or_else(|| "-".to_string());
    let plugged = if is_plugged_in() { 1 } else { 0 };

    println!(
        "{{\"mode\":\"{}\",\"stop_pct\":{},\"resume_pct\":{},\"sconfig_10\":{},\"cap\":{},\"status\":\"{}\",\"cur_ma\":{},\"volt_mv\":{},\"temp_c\":{:.1},\"night\":{},\"sconfig\":\"{}\",\"plugged\":{}}}",
        cfg.mode.as_str(),
        cfg.stop_pct,
        cfg.resume_pct,
        if cfg.sconfig_10 { 1 } else { 0 },
        cap,
        status,
        cur_ua / 1000,
        volt_uv / 1000,
        (temp_deci as f32) / 10.0,
        night,
        sconfig,
        plugged
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("status");

    match cmd {
        "daemon" => run_daemon(),
        "status" => print_status_json(),
        "cycle" => {
            let mut cfg = load_config();
            cfg.mode = cfg.mode.next();
            let _ = save_config(&cfg);
            apply_once(&cfg);
            let cap = read_i32(NODE_CAP).unwrap_or(-1);
            let cur_ma = read_i32(NODE_CUR).unwrap_or(0) / 1000;
            let night = read_i32(NODE_NIGHT).unwrap_or(-1);
            println!(
                "Mode: {} (range {}-{}%) | cap={}% cur={}mA night={}",
                cfg.mode.as_str(),
                cfg.resume_pct,
                cfg.stop_pct,
                cap,
                cur_ma,
                night
            );
        }
        "set" => {
            let mut cfg = load_config();
            for pair in args.iter().skip(2) {
                if let Some((k, v)) = pair.split_once('=') {
                    match k {
                        "mode" => cfg.mode = Mode::from_str(v),
                        "stop_pct" => {
                            if let Ok(n) = v.parse::<i32>() {
                                cfg.stop_pct = n.clamp(50, 95);
                            }
                        }
                        "resume_pct" => {
                            if let Ok(n) = v.parse::<i32>() {
                                cfg.resume_pct = n.clamp(40, 90);
                            }
                        }
                        "sconfig_10" => {
                            cfg.sconfig_10 = v == "1" || v.eq_ignore_ascii_case("true");
                        }
                        _ => {}
                    }
                }
            }
            if cfg.resume_pct >= cfg.stop_pct {
                cfg.resume_pct = (cfg.stop_pct - 5).max(40);
            }
            if let Err(e) = save_config(&cfg) {
                eprintln!("save error: {}", e);
                std::process::exit(1);
            }
            apply_once(&cfg);
            print_status_json();
        }
        _ => {
            eprintln!("Usage: qcom_bypass <daemon|status|cycle|set key=val ...>");
            std::process::exit(1);
        }
    }
}

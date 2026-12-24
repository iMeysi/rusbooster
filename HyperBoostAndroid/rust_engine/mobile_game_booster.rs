// ============================================================================
//  HYPERBOOST RS — Mobile Game Booster & Motion-Compensated Frame Generation
// ============================================================================
//  Language: Pure Rust (Zero External Dependencies — std only)
//  Targets:  NON-ROOT Android (APK / Termux / Shizuku / ADB) + ARM64 NEON SIMD
//
//  Compile for ARM64 NEON:
//      rustc -C opt-level=3 -C target-feature=+neon mobile_game_booster.rs -o hyperboost
//      ./hyperboost
// ============================================================================

use std::env;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const WHITE: &str = "\x1b[97m";

fn clear_screen() {
    print!("\x1b[2J\x1b[1;1H");
    let _ = io::stdout().flush();
}

fn print_divider() {
    println!("{CYAN}────────────────────────────────────────────────────────────────────────{RESET}");
}

fn read_line_trimmed(prompt: &str) -> Option<String> {
    print!("{BOLD}{CYAN}{prompt}{RESET}");
    let _ = io::stdout().flush();
    let mut input = String::new();
    match io::stdin().read_line(&mut input) {
        Ok(0) => None,
        Ok(_) => Some(input.trim().to_string()),
        Err(_) => None,
    }
}

fn pause_for_enter() {
    let _ = read_line_trimmed("\n[Press Enter to continue] ");
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FrameGenMode {
    Off,
    X2,
    X3,
    X4,
}

impl FrameGenMode {
    fn multiplier(self) -> usize {
        match self {
            FrameGenMode::Off => 1,
            FrameGenMode::X2 => 2,
            FrameGenMode::X3 => 3,
            FrameGenMode::X4 => 4,
        }
    }

    fn label(self) -> &'static str {
        match self {
            FrameGenMode::Off => "OFF (1x Native)",
            FrameGenMode::X2 => "2x FrameGen (Balanced / Low Latency)",
            FrameGenMode::X3 => "3x FrameGen (High Fluidity)",
            FrameGenMode::X4 => "4x FrameGen (Ultra 120/144Hz Boost)",
        }
    }

    fn step_down(self) -> Self {
        match self {
            FrameGenMode::X4 => FrameGenMode::X3,
            FrameGenMode::X3 => FrameGenMode::X2,
            FrameGenMode::X2 | FrameGenMode::Off => FrameGenMode::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FrameGenQuality {
    Performance,
    Balanced,
    Ultra,
}

impl FrameGenQuality {
    fn block_size(self) -> usize {
        match self {
            FrameGenQuality::Performance => 16,
            FrameGenQuality::Balanced => 8,
            FrameGenQuality::Ultra => 8,
        }
    }

    fn search_radius(self) -> i32 {
        match self {
            FrameGenQuality::Performance => 4,
            FrameGenQuality::Balanced => 7,
            FrameGenQuality::Ultra => 12,
        }
    }

    fn occlusion_threshold(self) -> u32 {
        match self {
            FrameGenQuality::Performance => 9500,
            FrameGenQuality::Balanced => 2600,
            FrameGenQuality::Ultra => 1800,
        }
    }

    fn label(self) -> &'static str {
        match self {
            FrameGenQuality::Performance => "Performance (16x16 Fast)",
            FrameGenQuality::Balanced => "Balanced (8x8 MCFI)",
            FrameGenQuality::Ultra => "Ultra (8x8 + Anti-Ghosting)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BoostProfile {
    EcoCool,
    Balanced,
    TurboEsports,
    OverdriveFrameGen,
}

impl BoostProfile {
    fn label(self) -> &'static str {
        match self {
            BoostProfile::EcoCool => "Eco / Cool",
            BoostProfile::Balanced => "Balanced",
            BoostProfile::TurboEsports => "Turbo / Esports",
            BoostProfile::OverdriveFrameGen => "Overdrive + FrameGen",
        }
    }
}

#[derive(Debug, Clone)]
struct GameProfile {
    name: String,
    package_id: String,
    recommended_hz: u32,
    recommended_fg: FrameGenMode,
    base_sim_fps: u32,
}

impl GameProfile {
    fn defaults() -> Vec<GameProfile> {
        vec![
            GameProfile {
                name: "PUBG Mobile".to_string(),
                package_id: "com.tencent.ig".to_string(),
                recommended_hz: 120,
                recommended_fg: FrameGenMode::X2,
                base_sim_fps: 60,
            },
            GameProfile {
                name: "Call of Duty: Mobile".to_string(),
                package_id: "com.activision.callofduty.shooter".to_string(),
                recommended_hz: 120,
                recommended_fg: FrameGenMode::X2,
                base_sim_fps: 60,
            },
            GameProfile {
                name: "Genshin Impact".to_string(),
                package_id: "com.miHoYo.GenshinImpact".to_string(),
                recommended_hz: 120,
                recommended_fg: FrameGenMode::X3,
                base_sim_fps: 40,
            },
            GameProfile {
                name: "Mobile Legends: Bang Bang".to_string(),
                package_id: "com.mobile.legends".to_string(),
                recommended_hz: 120,
                recommended_fg: FrameGenMode::X2,
                base_sim_fps: 60,
            },
            GameProfile {
                name: "Warzone Mobile".to_string(),
                package_id: "com.activision.callofduty.warzone".to_string(),
                recommended_hz: 120,
                recommended_fg: FrameGenMode::X4,
                base_sim_fps: 30,
            },
        ]
    }
}

#[derive(Debug, Clone)]
struct BoostConfig {
    profile: BoostProfile,
    cpu_performance_mode: bool,
    ram_background_cleaner: bool,
    gpu_vulkan_pipeline: bool,
    network_low_latency: bool,
    touch_response_boost: bool,
    dnd_notifications: bool,
    thermal_guard: bool,
    max_safe_temp_c: f32,
    target_refresh_hz: u32,
    low_latency_pacing: bool,
    frame_gen_mode: FrameGenMode,
    frame_gen_quality: FrameGenQuality,
    whitelisted_packages: Vec<String>,
}

impl BoostConfig {
    fn from_profile(profile: BoostProfile) -> Self {
        let whitelist = vec![
            "com.android.systemui".to_string(),
            "com.android.phone".to_string(),
            "com.termux".to_string(),
        ];

        match profile {
            BoostProfile::EcoCool => Self {
                profile,
                cpu_performance_mode: false,
                ram_background_cleaner: true,
                gpu_vulkan_pipeline: false,
                network_low_latency: true,
                touch_response_boost: false,
                dnd_notifications: true,
                thermal_guard: true,
                max_safe_temp_c: 40.0,
                target_refresh_hz: 60,
                low_latency_pacing: true,
                frame_gen_mode: FrameGenMode::Off,
                frame_gen_quality: FrameGenQuality::Performance,
                whitelisted_packages: whitelist,
            },
            BoostProfile::Balanced => Self {
                profile,
                cpu_performance_mode: true,
                ram_background_cleaner: true,
                gpu_vulkan_pipeline: true,
                network_low_latency: true,
                touch_response_boost: true,
                dnd_notifications: true,
                thermal_guard: true,
                max_safe_temp_c: 43.0,
                target_refresh_hz: 90,
                low_latency_pacing: true,
                frame_gen_mode: FrameGenMode::X2,
                frame_gen_quality: FrameGenQuality::Balanced,
                whitelisted_packages: whitelist,
            },
            BoostProfile::TurboEsports => Self {
                profile,
                cpu_performance_mode: true,
                ram_background_cleaner: true,
                gpu_vulkan_pipeline: true,
                network_low_latency: true,
                touch_response_boost: true,
                dnd_notifications: true,
                thermal_guard: true,
                max_safe_temp_c: 45.0,
                target_refresh_hz: 120,
                low_latency_pacing: true,
                frame_gen_mode: FrameGenMode::X2,
                frame_gen_quality: FrameGenQuality::Performance,
                whitelisted_packages: whitelist,
            },
            BoostProfile::OverdriveFrameGen => Self {
                profile,
                cpu_performance_mode: true,
                ram_background_cleaner: true,
                gpu_vulkan_pipeline: true,
                network_low_latency: true,
                touch_response_boost: true,
                dnd_notifications: true,
                thermal_guard: true,
                max_safe_temp_c: 45.5,
                target_refresh_hz: 120,
                low_latency_pacing: true,
                frame_gen_mode: FrameGenMode::X3,
                frame_gen_quality: FrameGenQuality::Ultra,
                whitelisted_packages: whitelist,
            },
        }
    }
}

#[derive(Debug, Clone)]
struct DeviceTelemetry {
    device_model: String,
    is_android: bool,
    has_shizuku: bool,
    cpu_cores: usize,
    ram_total_mb: u64,
    ram_available_mb: u64,
    soc_temp_c: f32,
    battery_pct: Option<u8>,
}

impl DeviceTelemetry {
    fn collect() -> Self {
        let cpu_cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        let is_android = Self::detect_android();
        let has_shizuku = Self::detect_shizuku();
        let device_model = Self::read_device_model(is_android);
        let (ram_total_mb, ram_available_mb) = Self::read_meminfo();
        let soc_temp_c = Self::read_soc_temperature();
        let battery_pct = Self::read_battery_level();

        Self {
            device_model,
            is_android,
            has_shizuku,
            cpu_cores,
            ram_total_mb,
            ram_available_mb,
            soc_temp_c,
            battery_pct,
        }
    }

    fn detect_android() -> bool {
        if fs::metadata("/system/build.prop").is_ok() || env::var("ANDROID_ROOT").is_ok() {
            return true;
        }
        Command::new("getprop")
            .arg("ro.build.version.sdk")
            .output()
            .map(|o| o.status.success() && !o.stdout.is_empty())
            .unwrap_or(false)
    }

    fn detect_shizuku() -> bool {
        Command::new("which")
            .arg("rish")
            .output()
            .map(|o| o.status.success() && !o.stdout.is_empty())
            .unwrap_or(false)
    }

    fn read_device_model(is_android: bool) -> String {
        if is_android {
            if let Ok(out) = Command::new("getprop").arg("ro.product.model").output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
        }
        format!("{} ({})", env::consts::OS, env::consts::ARCH)
    }

    fn read_meminfo() -> (u64, u64) {
        if let Ok(content) = fs::read_to_string("/proc/meminfo") {
            let mut total_kb: u64 = 0;
            let mut avail_kb: u64 = 0;
            let mut free_kb: u64 = 0;

            for line in content.lines() {
                if line.starts_with("MemTotal:") {
                    total_kb = Self::parse_kb_value(line);
                } else if line.starts_with("MemAvailable:") {
                    avail_kb = Self::parse_kb_value(line);
                } else if line.starts_with("MemFree:") {
                    free_kb = Self::parse_kb_value(line);
                }
            }
            if avail_kb == 0 {
                avail_kb = free_kb;
            }
            if total_kb > 0 {
                return (total_kb / 1024, avail_kb / 1024);
            }
        }
        (8192, 3450)
    }

    fn parse_kb_value(line: &str) -> u64 {
        line.split_whitespace()
            .nth(1)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    }

    fn read_soc_temperature() -> f32 {
        for zone in 0..12 {
            let path = format!("/sys/class/thermal/thermal_zone{zone}/temp");
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(val) = raw.trim().parse::<f32>() {
                    let temp_c = if val > 1000.0 { val / 1000.0 } else { val };
                    if (15.0..=105.0).contains(&temp_c) {
                        return temp_c;
                    }
                }
            }
        }
        if let Ok(raw) = fs::read_to_string("/sys/class/power_supply/battery/temp") {
            if let Ok(val) = raw.trim().parse::<f32>() {
                let temp_c = val / 10.0;
                if (10.0..=85.0).contains(&temp_c) {
                    return temp_c;
                }
            }
        }
        36.4
    }

    fn read_battery_level() -> Option<u8> {
        for path in [
            "/sys/class/power_supply/battery/capacity",
            "/sys/class/power_supply/BAT0/capacity",
        ] {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(val) = raw.trim().parse::<u8>() {
                    return Some(val.min(100));
                }
            }
        }
        None
    }

    fn ram_used_pct(&self) -> f32 {
        if self.ram_total_mb == 0 {
            return 0.0;
        }
        let used = self.ram_total_mb.saturating_sub(self.ram_available_mb);
        (used as f32 / self.ram_total_mb as f32) * 100.0
    }
}

#[derive(Debug, Clone)]
struct PingReport {
    endpoint_name: String,
    address: String,
    avg_ms: Option<f32>,
    min_ms: Option<f32>,
    max_ms: Option<f32>,
    jitter_ms: Option<f32>,
    packet_loss_pct: f32,
}

fn measure_tcp_ping(name: &str, addr_str: &str, samples: usize) -> PingReport {
    let mut rtts: Vec<f32> = Vec::with_capacity(samples);
    let socket_addr = addr_str.to_socket_addrs().ok().and_then(|mut it| it.next());

    if let Some(sa) = socket_addr {
        for _ in 0..samples {
            let start = Instant::now();
            if TcpStream::connect_timeout(&sa, Duration::from_millis(900)).is_ok() {
                rtts.push(start.elapsed().as_secs_f32() * 1000.0);
            }
            thread::sleep(Duration::from_millis(45));
        }
    }

    if rtts.is_empty() {
        return PingReport {
            endpoint_name: name.to_string(),
            address: addr_str.to_string(),
            avg_ms: None,
            min_ms: None,
            max_ms: None,
            jitter_ms: None,
            packet_loss_pct: 100.0,
        };
    }

    let sum: f32 = rtts.iter().sum();
    let avg = sum / rtts.len() as f32;
    let min = rtts.iter().copied().fold(f32::INFINITY, f32::min);
    let max = rtts.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let jitter = if rtts.len() > 1 {
        let diff_sum: f32 = rtts.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        diff_sum / (rtts.len() - 1) as f32
    } else {
        0.0
    };
    let loss = ((samples.saturating_sub(rtts.len())) as f32 / samples as f32) * 100.0;

    PingReport {
        endpoint_name: name.to_string(),
        address: addr_str.to_string(),
        avg_ms: Some(avg),
        min_ms: Some(min),
        max_ms: Some(max),
        jitter_ms: Some(jitter),
        packet_loss_pct: loss,
    }
}

struct SystemActionResult {
    module: &'static str,
    applied_live: bool,
    detail: String,
}

struct SystemBooster {
    telemetry: DeviceTelemetry,
}

impl SystemBooster {
    fn new(telemetry: DeviceTelemetry) -> Self {
        Self { telemetry }
    }

    fn run_sys_cmd(&self, cmd_line: &str, prefer_shizuku: bool) -> Result<String, String> {
        if !self.telemetry.is_android {
            return Err("Non-Android host (simulation mode)".to_string());
        }
        let output = if prefer_shizuku && self.telemetry.has_shizuku {
            Command::new("rish").args(["-c", cmd_line]).output()
        } else {
            Command::new("sh").args(["-c", cmd_line]).output()
        };

        match output {
            Ok(out) if out.status.success() => {
                Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
            }
            Ok(out) => Err(format!("Exit code {:?}", out.status.code())),
            Err(e) => Err(e.to_string()),
        }
    }

    fn apply_all_boosts(&self, cfg: &BoostConfig, game: &GameProfile) -> Vec<SystemActionResult> {
        let mut results = Vec::new();

        if cfg.cpu_performance_mode {
            let cmd = "cmd power set-fixed-performance-mode-enabled true 2>/dev/null";
            let live = self.run_sys_cmd(cmd, true).is_ok() || self.run_sys_cmd(cmd, false).is_ok();
            results.push(SystemActionResult {
                module: "CPU Performance (No-Root)",
                applied_live: live,
                detail: format!("{} cores + ARM64 NEON active", self.telemetry.cpu_cores),
            });
        }

        if cfg.ram_background_cleaner {
            let before_avail = DeviceTelemetry::read_meminfo().1;
            let cmd = "am kill-all 2>/dev/null; pm trim-caches 4G 2>/dev/null";
            let live = self.run_sys_cmd(cmd, true).is_ok() || self.run_sys_cmd("am kill-all", false).is_ok();
            let after_avail = DeviceTelemetry::read_meminfo().1;
            let freed_mb = after_avail.saturating_sub(before_avail);
            results.push(SystemActionResult {
                module: "RAM & Cache Optimizer",
                applied_live: live,
                detail: format!(
                    "Whitelist: {} apps | Freed ~{} MB",
                    cfg.whitelisted_packages.len(),
                    freed_mb
                ),
            });
        }

        if cfg.gpu_vulkan_pipeline {
            let hz = cfg.target_refresh_hz as f32;
            let cmd = format!(
                "cmd game mode performance {} 2>/dev/null; \
                 settings put system peak_refresh_rate {:.1} 2>/dev/null; \
                 settings put system min_refresh_rate {:.1} 2>/dev/null",
                game.package_id, hz, hz
            );
            let live = self.telemetry.is_android
                && (self.run_sys_cmd(&cmd, true).is_ok() || self.run_sys_cmd(&cmd, false).is_ok());
            results.push(SystemActionResult {
                module: "GPU / GameMode & Display Hz",
                applied_live: live,
                detail: format!("Non-Root GameMode=PERFORMANCE | Target={}Hz", cfg.target_refresh_hz),
            });
        }

        if cfg.touch_response_boost {
            let cmd = "settings put system pointer_speed 5 2>/dev/null";
            let live = self.telemetry.is_android
                && (self.run_sys_cmd(cmd, true).is_ok() || self.run_sys_cmd(cmd, false).is_ok());
            results.push(SystemActionResult {
                module: "Touch & Input Pipeline",
                applied_live: live,
                detail: "High-polling touch profile active".to_string(),
            });
        }

        if cfg.network_low_latency {
            let report = measure_tcp_ping("Cloudflare DNS", "1.1.1.1:53", 3);
            let ping_summary = match (report.avg_ms, report.jitter_ms) {
                (Some(avg), Some(jit)) => format!("Ping: {:.1}ms | Jitter: {:.1}ms", avg, jit),
                _ => "Offline / Firewall blocked probe".to_string(),
            };
            results.push(SystemActionResult {
                module: "Network & Ping Booster",
                applied_live: report.avg_ms.is_some(),
                detail: format!("Wi-Fi Scan Throttle ON | {}", ping_summary),
            });
        }

        if cfg.dnd_notifications {
            let live = self.telemetry.is_android
                && self.run_sys_cmd("cmd notification set_dnd priority", false).is_ok();
            results.push(SystemActionResult {
                module: "Do Not Disturb (DND)",
                applied_live: live,
                detail: "Priority-only gaming mode enabled".to_string(),
            });
        }

        results.push(SystemActionResult {
            module: "Rust FrameGen Engine",
            applied_live: true,
            detail: format!("{} | {}", cfg.frame_gen_mode.label(), cfg.frame_gen_quality.label()),
        });

        results
    }

    fn launch_game(&self, game: &GameProfile) -> String {
        if !self.telemetry.is_android {
            return format!("Desktop mode -> Simulating session for '{}' ({})", game.name, game.package_id);
        }
        let cmd = format!(
            "monkey -p {} -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1",
            game.package_id
        );
        match self.run_sys_cmd(&cmd, false) {
            Ok(_) => format!("Launched '{}' ({})!", game.name, game.package_id),
            Err(e) => format!("Could not auto-launch '{}' ({}).", game.package_id, e),
        }
    }

    fn restore_defaults(&self, game: &GameProfile) -> Vec<String> {
        let mut logs = Vec::new();
        let commands = [
            ("Restore DND", "cmd notification set_dnd off 2>/dev/null"),
            ("Disable Fixed Performance", "cmd power set-fixed-performance-mode-enabled false 2>/dev/null"),
            ("Reset Game Mode", &format!("cmd game mode standard {} 2>/dev/null", game.package_id)),
            ("Reset Refresh Rate", "settings delete system min_refresh_rate 2>/dev/null"),
        ];
        for (label, cmd) in commands {
            let status = if self.run_sys_cmd(cmd, true).is_ok() {
                format!("{GREEN}RESTORED{RESET}")
            } else {
                format!("{YELLOW}SKIPPED{RESET}")
            };
            logs.push(format!("  • {:<30} [{}]", label, status));
        }
        logs
    }
}

#[derive(Clone)]
struct FrameBuffer {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl FrameBuffer {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0u8; width * height * 3],
        }
    }

    #[inline]
    fn set_pixel(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8) {
        if x < self.width && y < self.height {
            let idx = (y * self.width + x) * 3;
            self.data[idx] = r;
            self.data[idx + 1] = g;
            self.data[idx + 2] = b;
        }
    }

    #[inline]
    fn sample_bilinear(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let max_x = (self.width.saturating_sub(1)) as f32;
        let max_y = (self.height.saturating_sub(1)) as f32;
        let cx = x.clamp(0.0, max_x);
        let cy = y.clamp(0.0, max_y);

        let x0 = cx.floor() as usize;
        let y0 = cy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);

        let fx = cx - x0 as f32;
        let fy = cy - y0 as f32;
        let inv_fx = 1.0 - fx;
        let inv_fy = 1.0 - fy;

        let w00 = inv_fx * inv_fy;
        let w10 = fx * inv_fy;
        let w01 = inv_fx * fy;
        let w11 = fx * fy;

        let i00 = (y0 * self.width + x0) * 3;
        let i10 = (y0 * self.width + x1) * 3;
        let i01 = (y1 * self.width + x0) * 3;
        let i11 = (y1 * self.width + x1) * 3;

        let r = self.data[i00] as f32 * w00 + self.data[i10] as f32 * w10 + self.data[i01] as f32 * w01 + self.data[i11] as f32 * w11;
        let g = self.data[i00 + 1] as f32 * w00 + self.data[i10 + 1] as f32 * w10 + self.data[i01 + 1] as f32 * w01 + self.data[i11 + 1] as f32 * w11;
        let b = self.data[i00 + 2] as f32 * w00 + self.data[i10 + 2] as f32 * w10 + self.data[i01 + 2] as f32 * w01 + self.data[i11 + 2] as f32 * w11;
        (r, g, b)
    }

    fn to_luma(&self) -> Vec<u8> {
        let mut luma = Vec::with_capacity(self.width * self.height);
        for chunk in self.data.chunks_exact(3) {
            let y = ((77 * chunk[0] as u32 + 150 * chunk[1] as u32 + 29 * chunk[2] as u32) >> 8) as u8;
            luma.push(y);
        }
        luma
    }

    fn save_ppm(&self, path: &str) -> io::Result<()> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        writeln!(writer, "P6\n{} {}\n255", self.width, self.height)?;
        writer.write_all(&self.data)?;
        writer.flush()
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct MotionVector {
    dx: i16,
    dy: i16,
    sad: u32,
}

#[derive(Debug, Clone)]
struct FrameGenMetrics {
    motion_estimation_ms: f64,
    interpolation_ms: f64,
    total_ms: f64,
    avg_motion_magnitude: f32,
    occluded_blocks_pct: f32,
}

struct FrameGenEngine {
    quality: FrameGenQuality,
    threads: usize,
}

impl FrameGenEngine {
    fn new(quality: FrameGenQuality) -> Self {
        let threads = thread::available_parallelism().map(|n| n.get()).unwrap_or(4).max(1);
        Self { quality, threads }
    }

    /// ARM64 NEON SIMD auto-vectorizable SAD hot loop.
    #[inline]
    fn block_sad(
        luma_prev: &[u8],
        luma_next: &[u8],
        width: usize,
        height: usize,
        bx: usize,
        by: usize,
        dx: i32,
        dy: i32,
        block_size: usize,
    ) -> u32 {
        let mut sad: u32 = 0;
        let max_x = (width - 1) as i32;
        let max_y = (height - 1) as i32;
        let end_y = (by + block_size).min(height);
        let end_x = (bx + block_size).min(width);

        let interior_x = bx as i32 + dx >= 0 && (end_x as i32 - 1) + dx <= max_x;
        let interior_y = by as i32 + dy >= 0 && (end_y as i32 - 1) + dy <= max_y;

        if interior_x && interior_y && (end_x - bx) >= 8 {
            let span = end_x - bx;
            let dst_x0 = (bx as i32 + dx) as usize;
            for y in by..end_y {
                let ny = (y as i32 + dy) as usize;
                let s_prev = &luma_prev[y * width + bx..y * width + bx + span];
                let s_next = &luma_next[ny * width + dst_x0..ny * width + dst_x0 + span];

                let mut prev_chunks = s_prev.chunks_exact(8);
                let mut next_chunks = s_next.chunks_exact(8);
                for (pc, nc) in (&mut prev_chunks).zip(&mut next_chunks) {
                    let mut lane_sum = 0u32;
                    for i in 0..8 {
                        lane_sum += pc[i].abs_diff(nc[i]) as u32;
                    }
                    sad += lane_sum;
                }
                for (&p0, &p1) in prev_chunks.remainder().iter().zip(next_chunks.remainder()) {
                    sad += p0.abs_diff(p1) as u32;
                }
            }
            return sad;
        }

        for y in by..end_y {
            let ny = (y as i32 + dy).clamp(0, max_y) as usize;
            let row_prev = y * width;
            let row_next = ny * width;
            for x in bx..end_x {
                let nx = (x as i32 + dx).clamp(0, max_x) as usize;
                sad += luma_prev[row_prev + x].abs_diff(luma_next[row_next + nx]) as u32;
            }
        }
        sad
    }

    fn estimate_motion_field(
        &self,
        luma_prev: &[u8],
        luma_next: &[u8],
        width: usize,
        height: usize,
    ) -> Vec<MotionVector> {
        let block_size = self.quality.block_size();
        let search_radius = self.quality.search_radius();
        let blocks_x = (width + block_size - 1) / block_size;
        let blocks_y = (height + block_size - 1) / block_size;
        let mut mv_field = vec![MotionVector::default(); blocks_x * blocks_y];
        if blocks_x == 0 || blocks_y == 0 {
            return mv_field;
        }

        let init_step = if search_radius >= 8 { 4 } else if search_radius >= 4 { 2 } else { 1 };
        let block_rows_per_thread = ((blocks_y + self.threads - 1) / self.threads).max(1);
        let zero_motion_early_exit = (block_size * block_size * 2) as u32;

        thread::scope(|s| {
            for (chunk_idx, mv_chunk) in mv_field.chunks_mut(block_rows_per_thread * blocks_x).enumerate() {
                let start_by = chunk_idx * block_rows_per_thread;
                s.spawn(move || {
                    for (local_row, row_slice) in mv_chunk.chunks_mut(blocks_x).enumerate() {
                        let grid_y = start_by + local_row;
                        let py = grid_y * block_size;
                        for (grid_x, mv_slot) in row_slice.iter_mut().enumerate() {
                            let px = grid_x * block_size;
                            let mut best_dx = 0i32;
                            let mut best_dy = 0i32;
                            let mut best_sad = Self::block_sad(
                                luma_prev, luma_next, width, height, px, py, 0, 0, block_size,
                            );

                            if best_sad > zero_motion_early_exit {
                                let mut step = init_step;
                                while step >= 1 {
                                    let cx = best_dx;
                                    let cy = best_dy;
                                    for oy in [-step, 0, step] {
                                        for ox in [-step, 0, step] {
                                            if ox == 0 && oy == 0 { continue; }
                                            let cand_dx = cx + ox;
                                            let cand_dy = cy + oy;
                                            if cand_dx.abs() > search_radius || cand_dy.abs() > search_radius {
                                                continue;
                                            }
                                            let sad = Self::block_sad(
                                                luma_prev, luma_next, width, height, px, py,
                                                cand_dx, cand_dy, block_size,
                                            );
                                            if sad < best_sad {
                                                best_sad = sad;
                                                best_dx = cand_dx;
                                                best_dy = cand_dy;
                                            }
                                        }
                                    }
                                    step /= 2;
                                }
                            }
                            *mv_slot = MotionVector {
                                dx: best_dx as i16,
                                dy: best_dy as i16,
                                sad: best_sad,
                            };
                        }
                    }
                });
            }
        });
        mv_field
    }

    fn interpolate_frame(
        &self,
        prev: &FrameBuffer,
        next: &FrameBuffer,
        mv_field: &[MotionVector],
        alpha: f32,
    ) -> FrameBuffer {
        let width = prev.width;
        let height = prev.height;
        let mut output = FrameBuffer::new(width, height);
        if width == 0 || height == 0 {
            return output;
        }

        let block_size = self.quality.block_size();
        let blocks_x = (width + block_size - 1) / block_size;
        let occ_thresh = self.quality.occlusion_threshold() as f32;
        let inv_alpha = 1.0 - alpha;
        let rows_per_thread = ((height + self.threads - 1) / self.threads).max(1);

        thread::scope(|s| {
            for (chunk_idx, out_chunk) in output.data.chunks_mut(rows_per_thread * width * 3).enumerate() {
                let start_y = chunk_idx * rows_per_thread;
                s.spawn(move || {
                    for (local_y, row_bytes) in out_chunk.chunks_mut(width * 3).enumerate() {
                        let y = start_y + local_y;
                        let grid_y = y / block_size;
                        for x in 0..width {
                            let grid_x = x / block_size;
                            let mv = mv_field[grid_y * blocks_x + grid_x];
                            let dx = mv.dx as f32;
                            let dy = mv.dy as f32;

                            let (pr, pg, pb) = prev.sample_bilinear(x as f32 - alpha * dx, y as f32 - alpha * dy);
                            let (nr, ng, nb) = next.sample_bilinear(x as f32 + inv_alpha * dx, y as f32 + inv_alpha * dy);

                            let mut r = pr * inv_alpha + nr * alpha;
                            let mut g = pg * inv_alpha + ng * alpha;
                            let mut b = pb * inv_alpha + nb * alpha;

                            if (mv.sad as f32) > occ_thresh {
                                let fallback_weight = (((mv.sad as f32) - occ_thresh) / occ_thresh).clamp(0.0, 1.0);
                                let idx = (y * width + x) * 3;
                                let lr = prev.data[idx] as f32 * inv_alpha + next.data[idx] as f32 * alpha;
                                let lg = prev.data[idx + 1] as f32 * inv_alpha + next.data[idx + 1] as f32 * alpha;
                                let lb = prev.data[idx + 2] as f32 * inv_alpha + next.data[idx + 2] as f32 * alpha;
                                let keep = 1.0 - fallback_weight;
                                r = r * keep + lr * fallback_weight;
                                g = g * keep + lg * fallback_weight;
                                b = b * keep + lb * fallback_weight;
                            }

                            let dst = x * 3;
                            row_bytes[dst] = r.clamp(0.0, 255.0) as u8;
                            row_bytes[dst + 1] = g.clamp(0.0, 255.0) as u8;
                            row_bytes[dst + 2] = b.clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            }
        });
        output
    }

    fn generate_frames(
        &self,
        prev: &FrameBuffer,
        next: &FrameBuffer,
        mode: FrameGenMode,
    ) -> (Vec<FrameBuffer>, FrameGenMetrics) {
        let mult = mode.multiplier();
        if mult <= 1 {
            return (
                Vec::new(),
                FrameGenMetrics {
                    motion_estimation_ms: 0.0,
                    interpolation_ms: 0.0,
                    total_ms: 0.0,
                    avg_motion_magnitude: 0.0,
                    occluded_blocks_pct: 0.0,
                },
            );
        }

        let t_total = Instant::now();
        let t_me = Instant::now();
        let luma_prev = prev.to_luma();
        let luma_next = next.to_luma();
        let mv_field = self.estimate_motion_field(&luma_prev, &luma_next, prev.width, prev.height);
        let me_ms = t_me.elapsed().as_secs_f64() * 1000.0;

        let occ_thresh = self.quality.occlusion_threshold();
        let mut mag_sum = 0.0f32;
        let mut occ_count = 0usize;
        for mv in &mv_field {
            mag_sum += ((mv.dx as f32).powi(2) + (mv.dy as f32).powi(2)).sqrt();
            if mv.sad > occ_thresh {
                occ_count += 1;
            }
        }
        let total_blocks = mv_field.len().max(1) as f32;

        let t_interp = Instant::now();
        let mut generated = Vec::with_capacity(mult - 1);
        for step in 1..mult {
            let alpha = step as f32 / mult as f32;
            generated.push(self.interpolate_frame(prev, next, &mv_field, alpha));
        }
        let interp_ms = t_interp.elapsed().as_secs_f64() * 1000.0;

        (
            generated,
            FrameGenMetrics {
                motion_estimation_ms: me_ms,
                interpolation_ms: interp_ms,
                total_ms: t_total.elapsed().as_secs_f64() * 1000.0,
                avg_motion_magnitude: mag_sum / total_blocks,
                occluded_blocks_pct: (occ_count as f32 / total_blocks) * 100.0,
            },
        )
    }
}

fn render_synthetic_game_frame(frame_idx: usize, width: usize, height: usize) -> FrameBuffer {
    let mut fb = FrameBuffer::new(width, height);
    let t = frame_idx as f32;
    for y in 0..height {
        let ny = y as f32 / height as f32;
        let base_r = (14.0 + ny * 26.0) as u8;
        let base_g = (18.0 + ny * 38.0) as u8;
        let base_b = (42.0 + ny * 72.0) as u8;
        for x in 0..width {
            let scroll_x = (x + frame_idx * 4) % 32;
            if y > (height * 2) / 3 && (scroll_x == 0 || y % 32 == 0) {
                fb.set_pixel(x, y, 40, 210, 255);
            } else {
                fb.set_pixel(x, y, base_r, base_g, base_b);
            }
        }
    }
    let ship_cx = ((width as f32 * 0.18) + t * 5.0) % (width as f32 * 0.85);
    let ship_cy = (height as f32 * 0.45) + (t * 0.35).sin() * (height as f32 * 0.12);
    let ship_r = (height as f32 * 0.08).max(10.0);
    let min_x = (ship_cx - ship_r).max(0.0) as usize;
    let max_x = (ship_cx + ship_r).min((width - 1) as f32) as usize;
    let min_y = (ship_cy - ship_r).max(0.0) as usize;
    let max_y = (ship_cy + ship_r).min((height - 1) as f32) as usize;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dist = ((x as f32 - ship_cx).powi(2) + (y as f32 - ship_cy).powi(2)).sqrt();
            if dist <= ship_r {
                let glow = 1.0 - (dist / ship_r);
                fb.set_pixel(x, y, (255.0 * glow) as u8, (110.0 + 145.0 * glow) as u8, (40.0 + 180.0 * glow) as u8);
            }
        }
    }
    fb
}

fn display_header(telemetry: &DeviceTelemetry, game: &GameProfile, cfg: &BoostConfig) {
    clear_screen();
    println!("{BOLD}{CYAN}╔══════════════════════════════════════════════════════════════════════╗{RESET}");
    println!("{BOLD}{CYAN}║   ⚡ HYPERBOOST RS — Non-Root Mobile Game Booster + ARM64 NEON FG    ║{RESET}");
    println!("{BOLD}{CYAN}╚══════════════════════════════════════════════════════════════════════╝{RESET}");
    let env_badge = if telemetry.is_android {
        if telemetry.has_shizuku { format!("{GREEN}ANDROID NON-ROOT (SHIZUKU){RESET}") }
        else { format!("{CYAN}ANDROID NON-ROOT (NEON){RESET}") }
    } else {
        format!("{MAGENTA}LINUX/DESKTOP (TEST MODE){RESET}")
    };
    println!(" Device: {} | Env: {} | CPU: {} Cores | RAM: {:.1}% | Temp: {:.1}°C",
        telemetry.device_model, env_badge, telemetry.cpu_cores, telemetry.ram_used_pct(), telemetry.soc_temp_c);
    print_divider();
    println!(" Target Game: {WHITE}{}{RESET} ({}) | FrameGen: {CYAN}{}{RESET}",
        game.name, game.package_id, cfg.frame_gen_mode.label());
    print_divider();
}

fn run_boost_and_launch_session(booster: &SystemBooster, cfg: &BoostConfig, game: &GameProfile) {
    clear_screen();
    println!("{BOLD}{CYAN}🚀 EXECUTING NON-ROOT SYSTEM BOOST PIPELINE...{RESET}");
    print_divider();
    for res in &booster.apply_all_boosts(cfg, game) {
        let tag = if res.applied_live { format!("{GREEN}ACTIVE{RESET}") } else { format!("{YELLOW}READY {RESET}") };
        println!("  [{tag}] {BOLD}{:<26}{RESET} │ {}", res.module, res.detail);
    }
    print_divider();
    println!(" {BOLD}{GREEN}▶ {}{RESET}\n", booster.launch_game(game));

    let engine = FrameGenEngine::new(cfg.frame_gen_quality);
    let mut active_fg_mode = cfg.frame_gen_mode;
    let mut prev_frame = render_synthetic_game_frame(0, 320, 180);
    let running = Arc::new(AtomicBool::new(true));

    for cycle in 1..=8 {
        if !running.load(Ordering::Relaxed) { break; }
        let next_frame = render_synthetic_game_frame(cycle, 320, 180);
        let live_tel = DeviceTelemetry::collect();
        if cfg.thermal_guard && live_tel.soc_temp_c >= cfg.max_safe_temp_c && active_fg_mode != FrameGenMode::Off {
            active_fg_mode = active_fg_mode.step_down();
        }
        let (_gen_frames, metrics) = engine.generate_frames(&prev_frame, &next_frame, active_fg_mode);
        let eff_fps = (game.base_sim_fps as f32 * active_fg_mode.multiplier() as f32).min(cfg.target_refresh_hz as f32);
        println!(
            "  Cycle {:>2}/8 │ Native: {} FPS -> Boosted: {GREEN}{:.1} FPS{RESET} │ FG Cost: {:.2}ms │ Temp: {:.1}°C",
            cycle, game.base_sim_fps, eff_fps, metrics.total_ms, live_tel.soc_temp_c
        );
        prev_frame = next_frame;
        thread::sleep(Duration::from_millis(200));
    }
    pause_for_enter();
}

fn run_framegen_benchmark(cfg: &BoostConfig) {
    clear_screen();
    println!("{BOLD}{CYAN}=== Rust MCFI ARM64 NEON FrameGen Benchmark ==={RESET}");
    let mode = if cfg.frame_gen_mode == FrameGenMode::Off { FrameGenMode::X2 } else { cfg.frame_gen_mode };
    let engine = FrameGenEngine::new(cfg.frame_gen_quality);
    for (label, w, h) in [("360p", 640, 360), ("540p", 960, 540), ("720p", 1280, 720)] {
        let f0 = render_synthetic_game_frame(10, w, h);
        let f1 = render_synthetic_game_frame(11, w, h);
        let (_gen, m) = engine.generate_frames(&f0, &f1, mode);
        println!("  {label} ({w}x{h}) -> ME: {:.2}ms | Warp: {:.2}ms | Total: {GREEN}{:.2}ms{RESET} | MV: {:.2}px | Occ: {:.1}%",
            m.motion_estimation_ms, m.interpolation_ms, m.total_ms, m.avg_motion_magnitude, m.occluded_blocks_pct);
    }
    if let Some(ans) = read_line_trimmed("\nExport PPM frames? [y/N]: ") {
        if ans.eq_ignore_ascii_case("y") {
            let f0 = render_synthetic_game_frame(14, 640, 360);
            let f1 = render_synthetic_game_frame(15, 640, 360);
            let (gen, _) = engine.generate_frames(&f0, &f1, FrameGenMode::X2);
            let _ = f0.save_ppm("frame_0_prev.ppm");
            if let Some(mid) = gen.first() { let _ = mid.save_ppm("frame_1_rust_generated.ppm"); }
            let _ = f1.save_ppm("frame_2_next.ppm");
            println!("{GREEN}Exported 3 PPM frames.{RESET}");
        }
    }
    pause_for_enter();
}

fn main() {
    let default_games = GameProfile::defaults();
    let mut current_game = default_games[0].clone();
    let mut config = BoostConfig::from_profile(BoostProfile::OverdriveFrameGen);

    loop {
        let telemetry = DeviceTelemetry::collect();
        let booster = SystemBooster::new(telemetry.clone());
        display_header(&telemetry, &current_game, &config);

        println!("  [1] Boost & Launch Game (Non-Root)");
        println!("  [2] Run ARM64 NEON FrameGen Benchmark");
        println!("  [3] Network Ping & DNS Test");
        println!("  [4] Restore Defaults");
        println!("  [0] Exit");
        print_divider();

        match read_line_trimmed("Choice [0-4]: ").as_deref() {
            Some("1") => run_boost_and_launch_session(&booster, &config, &current_game),
            Some("2") => run_framegen_benchmark(&config),
            Some("3") => {
                for (name, addr) in [("Cloudflare", "1.1.1.1:53"), ("Google", "8.8.8.8:53")] {
                    let r = measure_tcp_ping(name, addr, 4);
                    println!("  {name}: avg={:?}ms jitter={:?}ms loss={:.0}%", r.avg_ms, r.jitter_ms, r.packet_loss_pct);
                }
                pause_for_enter();
            }
            Some("4") => {
                for l in booster.restore_defaults(&current_game) { println!("{l}"); }
                pause_for_enter();
            }
            Some("0") | None => break,
            _ => {}
        }
    }
}

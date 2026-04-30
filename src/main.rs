use eframe::egui;
use egui_plot::{Line, Plot, PlotPoints};
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use std::sync::Arc;
use std::process::Command;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
struct GpuProfile {
    power_limit: u32,
    core_offset: i32,
    mem_offset: i32,
    apply_on_boot: bool,
}

impl Default for GpuProfile {
    fn default() -> Self {
        Self {
            power_limit: 220,
            core_offset: 0,
            mem_offset: 0,
            apply_on_boot: false,
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    
    // Hidden CLI mode for auto-apply on boot
    if args.contains(&"--apply-profile".to_string()) {
        apply_profile_headless();
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([450.0, 900.0])
            .with_title("NV WAYLAND TUNER PRO"),
        ..Default::default()
    };
    
    eframe::run_native(
        "NV Wayland Tuner",
        options,
        Box::new(|cc| {
            setup_custom_style(&cc.egui_ctx);
            Ok(Box::new(TunerApp::new()))
        }),
    )
}

fn apply_profile_headless() {
    let config_path = "/etc/nv-wayland-tuner.json";
    if let Ok(content) = std::fs::read_to_string(config_path) {
        if let Ok(profile) = serde_json::from_str::<GpuProfile>(&content) {
            println!("Applying boot profile: {:?}", profile);
            let nvml = Nvml::init().expect("NVML Init failed");
            let mut device = nvml.device_by_index(0).expect("No GPU");
            
            // Power
            let _ = device.set_power_management_limit(profile.power_limit * 1000);
            
            // Ghost X11 for clocks
            let config = "Section \"Device\"\n Identifier \"Device0\"\n Driver \"nvidia\"\n Option \"Coolbits\" \"31\"\nEndSection";
            let _ = std::fs::write("/tmp/nv_xorg_boot.conf", config);
            let _ = Command::new("pkill").arg("-9").arg("-f").arg("Xorg :98").output();
            let _ = Command::new("/usr/lib/Xorg").args([":98", "-config", "/tmp/nv_xorg_boot.conf", "-noreset", "-sharevts", "-novtswitch"]).spawn();
            std::thread::sleep(Duration::from_secs(2));
            
            let _ = Command::new("nvidia-settings")
                .env("DISPLAY", ":98")
                .args(["-a", &format!("[gpu:0]/GPUGraphicsClockOffset[4]={}", profile.core_offset)])
                .args(["-a", &format!("[gpu:0]/GPUMemoryTransferRateOffset[4]={}", profile.mem_offset)])
                .output();
        }
    }
}

fn setup_custom_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(20, 20, 25);
    style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(118, 185, 0); 
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::BLACK);
    style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(0, 200, 255);
    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::BLACK);
    style.spacing.item_spacing = egui::vec2(10.0, 15.0);
    style.spacing.window_margin = egui::Margin::same(20.0);
    ctx.set_style(style);
}

struct TunerApp {
    nvml: Arc<Nvml>,
    gpu_name: String,
    current_temp: u32,
    current_power: u32,
    profile: GpuProfile,
    min_power: u32,
    max_power: u32,
    core_clock: u32,
    mem_clock: u32,
    max_core_clock: u32,
    temp_history: VecDeque<f64>,
    clock_history: VecDeque<f64>,
    last_update: Instant,
    proxy_active: bool,
    is_admin: bool,
    status_message: String,
}

impl TunerApp {
    fn new() -> Self {
        let nvml = Nvml::init().expect("Failed to init NVML");
        let device = nvml.device_by_index(0).expect("No GPU found");
        let gpu_name = device.name().unwrap_or_else(|_| "Unknown GPU".to_string());
        let power_constraints = device.power_management_limit_constraints().unwrap();
        let max_core = device.max_clock_info(Clock::Graphics).unwrap_or(2500);

        let profile = match std::fs::read_to_string("/etc/nv-wayland-tuner.json") {
            Ok(c) => serde_json::from_str(&c).unwrap_or_default(),
            Err(_) => GpuProfile {
                power_limit: device.power_management_limit().unwrap_or(220000) / 1000,
                ..Default::default()
            }
        };

        Self {
            nvml: Arc::new(nvml),
            gpu_name,
            current_temp: 0,
            current_power: 0,
            profile,
            min_power: power_constraints.min_limit / 1000,
            max_power: power_constraints.max_limit / 1000,
            core_clock: 0,
            mem_clock: 0,
            max_core_clock: max_core,
            temp_history: VecDeque::from(vec![0.0; 60]),
            clock_history: VecDeque::from(vec![0.0; 60]),
            last_update: Instant::now(),
            proxy_active: false,
            is_admin: unsafe { libc::getuid() == 0 },
            status_message: "System Ready".to_string(),
        }
    }

    fn init_proxy(&mut self) {
        let config = r#"
Section "ServerLayout"
    Identifier     "Layout0"
    Screen          0 "Screen0"
EndSection
Section "Device"
    Identifier     "Device0"
    Driver         "nvidia"
    Option         "Coolbits" "31"
    Option         "AllowEmptyInitialConfiguration" "true"
EndSection
Section "Screen"
    Identifier     "Screen0"
    Device         "Device0"
    DefaultDepth    24
    Option         "UseDisplayDevice" "none"
    SubSection     "Display"
        Depth       24
    EndSubSection
EndSection
"#;
        let _ = std::fs::write("/tmp/nv_xorg.conf", config);
        let _ = std::fs::remove_file("/tmp/.X99-lock");
        let _ = Command::new("pkill").arg("-9").arg("-f").arg("Xorg :99").output();
        let log_file = std::fs::File::create("/tmp/nv_tuner_x11.log").unwrap();
        let child = Command::new("/usr/lib/Xorg").args([":99", "-config", "/tmp/nv_xorg.conf", "-noreset", "-sharevts", "-novtswitch"])
            .stdout(log_file.try_clone().unwrap()).stderr(log_file).spawn();
        
        if child.is_ok() {
            std::thread::sleep(Duration::from_millis(2000));
            self.proxy_active = true;
            self.status_message = "✔ Proxy Active".to_string();
        }
    }

    fn save_profile(&mut self) {
        if !self.is_admin { self.status_message = "✖ Error: Need Admin".to_string(); return; }
        let json = serde_json::to_string_pretty(&self.profile).unwrap();
        if std::fs::write("/etc/nv-wayland-tuner.json", json).is_ok() {
            self.status_message = "✔ Profile saved".to_string();
            if self.profile.apply_on_boot { self.setup_systemd_service(); }
        }
    }

    fn setup_systemd_service(&self) {
        let exe = std::env::current_exe().unwrap();
        let service = format!(r#"[Unit]
Description=NV Wayland Tuner Boot Optimizer
After=graphical.target
[Service]
Type=oneshot
ExecStart={} --apply-profile
RemainAfterExit=yes
[Install]
WantedBy=multi-user.target
"#, exe.to_string_lossy());
        let _ = std::fs::write("/etc/systemd/system/nv-tuner.service", service);
        let _ = Command::new("systemctl").arg("enable").arg("nv-tuner.service").output();
    }

    fn relaunch_as_admin(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let output = Command::new("zenity").arg("--password").arg("--title=Admin Elevation").output();
            if let Ok(out) = output {
                let pw = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !pw.is_empty() {
                    let _ = Command::new("sh").arg("-c").arg(format!("echo '{}' | sudo -S -E {}", pw, exe.to_string_lossy())).spawn();
                    std::process::exit(0);
                }
            }
        }
    }

    fn refresh_stats(&mut self) {
        if let Ok(device) = self.nvml.device_by_index(0) {
            self.current_temp = device.temperature(TemperatureSensor::Gpu).unwrap_or(0);
            self.current_power = device.power_usage().unwrap_or(0) / 1000;
            self.core_clock = device.clock_info(Clock::Graphics).unwrap_or(0);
            self.mem_clock = device.clock_info(Clock::Memory).unwrap_or(0);
            self.temp_history.push_back(self.current_temp as f64);
            if self.temp_history.len() > 60 { self.temp_history.pop_front(); }
            self.clock_history.push_back(self.core_clock as f64);
            if self.clock_history.len() > 60 { self.clock_history.pop_front(); }
        }
    }

    fn apply_changes(&mut self) {
        let mut results = Vec::new();
        if let Ok(mut device) = self.nvml.device_by_index(0) {
            match device.set_power_management_limit(self.profile.power_limit * 1000) {
                Ok(_) => results.push("Power OK".to_string()),
                Err(e) => results.push(format!("Power Err: {}", e)),
            }
        }
        let output = Command::new("nvidia-settings").env("DISPLAY", ":99")
            .args(["-a", &format!("[gpu:0]/GPUGraphicsClockOffset[4]={}", self.profile.core_offset)])
            .args(["-a", &format!("[gpu:0]/GPUMemoryTransferRateOffset[4]={}", self.profile.mem_offset)]).output();
        if let Ok(out) = output {
            if out.status.success() { results.push("Clocks OK".to_string()); } else { results.push("Clock Err".to_string()); }
        }
        self.status_message = results.join(" | ");
    }
}

impl eframe::App for TunerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_update.elapsed() > Duration::from_millis(500) {
            self.refresh_stats();
            self.last_update = Instant::now();
        }

        let panel_frame = egui::Frame::none().fill(egui::Color32::from_rgb(15, 15, 18)).inner_margin(20.0);

        egui::CentralPanel::default().frame(panel_frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.is_admin {
                    if ui.add(egui::Button::new("🔐 ADMIN MODE").fill(egui::Color32::from_rgb(255, 100, 100))).clicked() { self.relaunch_as_admin(); }
                } else {
                    ui.label(egui::RichText::new("🔓 ADMIN ACTIVE").color(egui::Color32::from_rgb(0, 255, 150)).size(12.0));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(egui::RichText::new("V 0.1.0").size(9.0).weak()); });
            });

            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("NVIDIA").color(egui::Color32::from_rgb(118, 185, 0)).strong().size(12.0));
                ui.heading(egui::RichText::new(&self.gpu_name).strong().size(22.0).color(egui::Color32::WHITE));
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);

            ui.columns(2, |cols| {
                let temp_points: PlotPoints = self.temp_history.iter().enumerate().map(|(i, &v)| [i as f64, v]).collect();
                Plot::new("temp").height(80.0).show_axes([false, true]).show_grid(false).show(&mut cols[0], |p| p.line(Line::new(temp_points).color(egui::Color32::from_rgb(0, 255, 150))));
                let clock_points: PlotPoints = self.clock_history.iter().enumerate().map(|(i, &v)| [i as f64, v]).collect();
                Plot::new("clock").height(80.0).show_axes([false, true]).show_grid(false).show(&mut cols[1], |p| p.line(Line::new(clock_points).color(egui::Color32::from_rgb(0, 200, 255))));
            });

            ui.add_space(20.0);
            ui.columns(2, |columns| {
                columns[0].vertical_centered(|ui| { ui.label("CURRENT TEMP"); ui.label(egui::RichText::new(format!("{}°c", self.current_temp)).size(32.0).strong().color(egui::Color32::from_rgb(0, 255, 150))); });
                columns[1].vertical_centered(|ui| { ui.label("POWER"); ui.label(egui::RichText::new(format!("{}W", self.current_power)).size(32.0).strong().color(egui::Color32::from_rgb(0, 200, 255))); });
            });

            ui.add_space(10.0);
            ui.group(|ui| {
                ui.horizontal(|ui| { ui.label("CORE"); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(egui::RichText::new(format!("Target: {} MHz", self.max_core_clock as i32 + self.profile.core_offset)).weak()); }); });
                ui.scope(|ui| { ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK); ui.add(egui::ProgressBar::new(self.core_clock as f32 / (self.max_core_clock as i32 + self.profile.core_offset) as f32).text(format!("{} MHz", self.core_clock)).fill(egui::Color32::from_rgb(0, 255, 150))); });
                ui.add_space(5.0);
                ui.horizontal(|ui| { ui.label("MEMORY"); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(egui::RichText::new(format!("Target: {} MHz", 7001 + self.profile.mem_offset)).weak()); }); });
                ui.scope(|ui| { ui.visuals_mut().override_text_color = Some(egui::Color32::BLACK); ui.add(egui::ProgressBar::new(self.mem_clock as f32 / (7001 + self.profile.mem_offset) as f32).text(format!("{} MHz", self.mem_clock)).fill(egui::Color32::from_rgb(0, 200, 255))); });
            });

            ui.add_space(20.0);
            ui.group(|ui| {
                ui.heading("TUNING CONTROLS");
                if !self.proxy_active {
                    if ui.button("🚀 INIT CLOCK PROXY").clicked() { self.init_proxy(); }
                } else { ui.colored_label(egui::Color32::from_rgb(0, 255, 150), "✔ GHOST X11 ACTIVE"); }

                ui.add_space(5.0);
                ui.label(format!("CORE OFFSET: {:+} MHz", self.profile.core_offset));
                ui.add(egui::Slider::new(&mut self.profile.core_offset, -200..=200).show_value(false).trailing_fill(true));
                ui.label(format!("MEMORY OFFSET: {:+} MHz", self.profile.mem_offset));
                ui.add(egui::Slider::new(&mut self.profile.mem_offset, -500..=1000).show_value(false).trailing_fill(true));
                ui.label(format!("POWER LIMIT: {}W", self.profile.power_limit));
                ui.add(egui::Slider::new(&mut self.profile.power_limit, self.min_power..=self.max_power).show_value(false).trailing_fill(true));
                
                ui.add_space(10.0);
                ui.checkbox(&mut self.profile.apply_on_boot, "⚡ APPLY PROFILE ON BOOT");
                
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("💾 SAVE").min_size(egui::vec2(100.0, 30.0))).clicked() { self.save_profile(); }
                    if ui.add(egui::Button::new(egui::RichText::new("APPLY ALL").strong()).fill(egui::Color32::from_rgb(118, 185, 0)).min_size(egui::vec2(200.0, 30.0))).clicked() { self.apply_changes(); }
                });
            });

            ui.add_space(10.0);
            ui.vertical_centered(|ui| { ui.label(egui::RichText::new(&self.status_message).color(egui::Color32::from_rgb(255, 200, 0)).size(11.0)); });
        });
        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

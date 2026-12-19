//! MoonyDetect v1.2.1: native in-game packet-health overlay plugin for Super Smash Bros. Ultimate (13.0.5).
//!
//! Read-only diagnostic tool: passively observes `nn::socket::RecvFrom` to analyze PIA UDP
//! packet timing/ordering and renders a toggleable Dear ImGui HUD via `libimgui_smash.nro`,
//! enriched with native station names, WiFi/Wired type, and RTT from `libssbu_pia_manager.nro`.

mod geoip;
mod history;
mod input;
mod net;
mod overlay;
mod time;

#[skyline::main(name = "moonydetect")]
pub fn main() {
    println!("[moonydetect] Installing read-only PIA packet monitor & ImGui overlay...");
    net::install();
    overlay::install();
    println!("[moonydetect] Ready (HUD toggles with R+D-Pad Up or ZL+ZR+D-Pad Down, same as Ultimate Latency).");
}

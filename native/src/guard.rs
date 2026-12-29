//! Vigilante: si la app se queda trabada o va a llenar la memoria, se cierra sola antes de congelar el equipo.
use std::{sync::atomic::{AtomicU64, Ordering::Relaxed}, thread, time::Duration};

/// Impar mientras la ventana trabaja, par mientras espera. Así, tapada o minimizada no cuenta como trabada.
static BEAT: AtomicU64 = AtomicU64::new(0);
/// Segundos seguidos dentro del mismo paso para darla por trabada.
const STUCK: u32 = 12;

pub struct Busy;
pub fn busy() -> Busy { BEAT.fetch_add(1, Relaxed); Busy }
impl Drop for Busy { fn drop(&mut self) { BEAT.fetch_add(1, Relaxed); } }

/// MB que usa la app y MB que le quedan libres al equipo.
#[cfg(target_os = "linux")]
fn memory() -> Option<(u64, u64)> {
    let find = |file: &str, key: &str| std::fs::read_to_string(file).ok()?.lines().find_map(|l| l.strip_prefix(key)?.split_whitespace().next()?.parse::<u64>().ok()).map(|k| k / 1024);
    Some((find("/proc/self/status", "VmRSS:")?, find("/proc/meminfo", "MemAvailable:")?))
}
#[cfg(not(target_os = "linux"))]
fn memory() -> Option<(u64, u64)> { None }

fn close(why: &str) -> ! {
    eprintln!("404 Hz se cierra: {why}"); if let Some(d) = crate::library::Store::file().parent() { let _ = std::fs::write(d.join("cierre.txt"), why); }
    // Salir normal puede quedarse esperando a lo que está trabado: a los dos segundos se corta.
    thread::spawn(|| std::process::exit(1)); thread::sleep(Duration::from_secs(2)); std::process::abort()
}
pub fn watch() {
    thread::spawn(|| { let (mut last, mut same) = (0, 0); loop {
        thread::sleep(Duration::from_secs(1)); let now = BEAT.load(Relaxed); if now % 2 == 1 && now == last { same += 1; } else { same = 0; } last = now;
        if same >= STUCK { close("la ventana dejó de responder"); }
        if let Some((mine, free)) = memory() && mine > 1500 && free < 600 { close(&format!("la memoria se estaba llenando (404 Hz usaba {mine} MB y quedaban {free} MB)")); }
    } });
}

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufWriter;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use doip_uds::{
    build_read_dids, parse_multi_did_response, parse_single_did_response, UdsTransport,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

use crate::channels::LogChannel;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggerSample {
    pub seq: u64,
    pub elapsed_ms: f64,
    pub timestamp_iso: String,
    pub values: BTreeMap<String, f64>,
    pub cycle_ms: f64,
    pub actual_hz: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggerStats {
    pub running: bool,
    pub total_samples: u64,
    pub error_count: u64,
    pub actual_hz: f64,
    pub avg_cycle_ms: f64,
    pub csv_path: Option<String>,
}

impl Default for LoggerStats {
    fn default() -> Self {
        Self {
            running: false,
            total_samples: 0,
            error_count: 0,
            actual_hz: 0.0,
            avg_cycle_ms: 0.0,
            csv_path: None,
        }
    }
}

pub struct LoggerHandle {
    pub stop_flag: Arc<AtomicBool>,
    pub stats: Arc<Mutex<LoggerStats>>,
}

/// Runs the high-speed multi-DID polling loop in a background Tokio task.
/// Groups channels by ECU address to pack multiple DIDs into single UDS 0x22 frames.
pub fn spawn_logger_task(
    app: AppHandle,
    transport: Arc<Mutex<Option<Box<dyn UdsTransport>>>>,
    channels: Vec<LogChannel>,
    target_hz: f64,
    csv_path: Option<String>,
) -> Result<LoggerHandle, String> {
    let active_channels: Vec<LogChannel> = channels.into_iter().filter(|c| c.enabled).collect();
    if active_channels.is_empty() {
        return Err("Select at least one channel to log".into());
    }

    // Prepare optional CSV writer upfront so errors surface immediately.
    let mut csv_writer = match &csv_path {
        Some(path) => {
            let file = File::create(path).map_err(|e| format!("Failed to create CSV file: {e}"))?;
            let mut wtr = csv::Writer::from_writer(BufWriter::new(file));
            let mut header = vec!["seq".to_string(), "timestamp_iso".into(), "elapsed_ms".into()];
            for ch in &active_channels {
                header.push(format!("{} ({})", ch.name, ch.unit));
            }
            wtr.write_record(&header)
                .map_err(|e| format!("Failed to write CSV header: {e}"))?;
            Some(wtr)
        }
        None => None,
    };

    // Group active channels by ECU logical address for batched UDS 0x22 reads.
    let mut grouped: BTreeMap<u16, Vec<LogChannel>> = BTreeMap::new();
    for ch in &active_channels {
        grouped.entry(ch.ecu_address).or_default().push(ch.clone());
    }

    let stop_flag = Arc::new(AtomicBool::new(false));
    let stats = Arc::new(Mutex::new(LoggerStats {
        running: true,
        csv_path: csv_path.clone(),
        ..Default::default()
    }));

    let task_stop = stop_flag.clone();
    let task_stats = stats.clone();

    tokio::spawn(async move {
        let start = Instant::now();
        let period = if target_hz > 0.0 {
            Some(Duration::from_secs_f64(1.0 / target_hz))
        } else {
            None // "Max Speed" mode
        };

        let mut seq: u64 = 0;
        let mut error_count: u64 = 0;
        let mut ema_cycle_ms: f64 = 0.0;
        let mut last_tick = Instant::now();
        let mut actual_hz: f64 = 0.0;
        let mut ecu_supports_batch: BTreeMap<u16, bool> =
            grouped.keys().map(|&k| (k, true)).collect();

        while !task_stop.load(Ordering::Relaxed) {
            let cycle_start = Instant::now();
            let mut values = BTreeMap::new();

            {
                let mut guard = transport.lock().await;
                let Some(tx) = guard.as_mut() else {
                    break;
                };

                for (&ecu_addr, ecu_channels) in &grouped {
                    if task_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let try_batch =
                        *ecu_supports_batch.get(&ecu_addr).unwrap_or(&true) && ecu_channels.len() > 1;

                    if try_batch {
                        const MAX_DIDS_PER_BATCH: usize = 8;
                        let mut batch_ok = true;
                        for chunk in ecu_channels.chunks(MAX_DIDS_PER_BATCH) {
                            let dids: Vec<u16> = chunk.iter().map(|c| c.did).collect();
                            let lens: Vec<(u16, usize)> = chunk
                                .iter()
                                .map(|c| (c.did, c.encoding.byte_len()))
                                .collect();
                            let req = build_read_dids(&dids);
                            match tx.send_uds(ecu_addr, &req).await {
                                Ok(resp) => match parse_multi_did_response(&lens, &resp) {
                                    Ok(parsed) => {
                                        for (ch, (_, raw)) in chunk.iter().zip(parsed.iter()) {
                                            if let Some(val) = ch.decode_value(raw) {
                                                values.insert(ch.id.clone(), val);
                                            }
                                        }
                                    }
                                    Err(_) => {
                                        // ECU may not support multi-DID batching; fall back to single-DID.
                                        ecu_supports_batch.insert(ecu_addr, false);
                                        batch_ok = false;
                                        break;
                                    }
                                },
                                Err(_) => {
                                    error_count += 1;
                                    batch_ok = false;
                                    break;
                                }
                            }
                        }
                        if batch_ok {
                            continue;
                        }
                    }

                    // Single-DID fallback (or single channel on this ECU)
                    for ch in ecu_channels {
                        let req = build_read_dids(&[ch.did]);
                        match tx.send_uds(ecu_addr, &req).await {
                            Ok(resp) => {
                                if let Ok(raw) = parse_single_did_response(ch.did, &resp) {
                                    if let Some(val) = ch.decode_value(&raw) {
                                        values.insert(ch.id.clone(), val);
                                    }
                                } else {
                                    error_count += 1;
                                }
                            }
                            Err(_) => {
                                error_count += 1;
                            }
                        }
                    }
                }
            }

            let cycle_ms = cycle_start.elapsed().as_secs_f64() * 1000.0;
            ema_cycle_ms = if seq == 0 {
                cycle_ms
            } else {
                ema_cycle_ms * 0.85 + cycle_ms * 0.15
            };

            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f64();
            if dt > 0.0 {
                let inst_hz = 1.0 / dt;
                actual_hz = if seq == 0 {
                    inst_hz
                } else {
                    actual_hz * 0.85 + inst_hz * 0.15
                };
            }
            last_tick = now;

            seq += 1;
            let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
            let timestamp_iso = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

            if let Some(wtr) = csv_writer.as_mut() {
                let mut row = Vec::with_capacity(3 + active_channels.len());
                row.push(seq.to_string());
                row.push(timestamp_iso.clone());
                row.push(format!("{:.2}", elapsed_ms));
                for ch in &active_channels {
                    match values.get(&ch.id) {
                        Some(v) => row.push(format!("{:.4}", v)),
                        None => row.push(String::new()),
                    }
                }
                let _ = wtr.write_record(&row);
                if seq % 20 == 0 {
                    let _ = wtr.flush();
                }
            }

            let sample = LoggerSample {
                seq,
                elapsed_ms,
                timestamp_iso,
                values,
                cycle_ms,
                actual_hz,
            };

            let _ = app.emit("logger-sample", &sample);

            {
                let mut st = task_stats.lock().await;
                st.total_samples = seq;
                st.error_count = error_count;
                st.actual_hz = actual_hz;
                st.avg_cycle_ms = ema_cycle_ms;
            }

            if let Some(target_period) = period {
                let elapsed = cycle_start.elapsed();
                if elapsed < target_period {
                    tokio::time::sleep(target_period - elapsed).await;
                }
            } else {
                tokio::task::yield_now().await;
            }
        }

        if let Some(mut wtr) = csv_writer {
            let _ = wtr.flush();
        }
        let mut st = task_stats.lock().await;
        st.running = false;
        let _ = app.emit("logger-stopped", st.clone());
    });

    Ok(LoggerHandle { stop_flag, stats })
}

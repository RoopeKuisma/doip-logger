mod channels;
mod logger;

use std::net::Ipv4Addr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use doip_uds::{
    build_clear_dtcs, build_read_dids, build_read_dtcs_by_status_mask, decode_ascii_did, did,
    discover_vehicles, parse_read_dtcs_response, parse_single_did_response, sid,
    validate_uds_response, DoipConnection, DoipTransport, DtcRecord, SimulatorTransport,
    UdsTransport, VehicleAnnouncement, DOIP_PORT,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

use crate::channels::{default_channels, LogChannel};
use crate::logger::{spawn_logger_task, LoggerHandle, LoggerStats};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub mode: String, // "disconnected" | "simulator" | "doip"
    pub host: Option<String>,
    pub vin: Option<String>,
    pub gateway_address: Option<u16>,
}

impl Default for ConnectionStatus {
    fn default() -> Self {
        Self {
            connected: false,
            mode: "disconnected".into(),
            host: None,
            vin: None,
            gateway_address: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcuModuleInfo {
    pub address: u16,
    pub address_hex: String,
    pub name: String,
    pub part_number: String,
    pub sw_version: String,
    pub hw_number: String,
    pub dtc_count: usize,
    pub dtcs: Vec<DtcRecord>,
}

pub struct AppState {
    transport: Arc<Mutex<Option<Box<dyn UdsTransport>>>>,
    status: Arc<Mutex<ConnectionStatus>>,
    logger: Arc<Mutex<Option<LoggerHandle>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            transport: Arc::new(Mutex::new(None)),
            status: Arc::new(Mutex::new(ConnectionStatus::default())),
            logger: Arc::new(Mutex::new(None)),
        }
    }
}

#[tauri::command]
async fn discover_doip_vehicles(broadcast_ip: Option<String>) -> Result<Vec<VehicleAnnouncement>, String> {
    let bcast = match broadcast_ip {
        Some(s) if !s.trim().is_empty() => Some(
            s.trim()
                .parse::<Ipv4Addr>()
                .map_err(|e| format!("Invalid broadcast IP: {e}"))?,
        ),
        _ => None,
    };
    discover_vehicles(bcast, Duration::from_millis(1200))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_simulator(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    stop_active_logger(&state).await;
    let sim = SimulatorTransport::new();
    let ann = SimulatorTransport::mock_announcement();

    {
        let mut tx = state.transport.lock().await;
        *tx = Some(Box::new(sim));
    }

    let status = ConnectionStatus {
        connected: true,
        mode: "simulator".into(),
        host: Some(ann.ip),
        vin: Some(ann.vin),
        gateway_address: Some(ann.logical_address),
    };
    *state.status.lock().await = status.clone();
    Ok(status)
}

#[tauri::command]
async fn connect_doip(
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
    client_address: Option<u16>,
    gateway_address: Option<u16>,
) -> Result<ConnectionStatus, String> {
    stop_active_logger(&state).await;
    let port = port.unwrap_or(DOIP_PORT);
    let client_addr = client_address.unwrap_or(0x0E80);

    let conn = DoipConnection::connect(
        host.trim(),
        port,
        client_addr,
        0x00,
        Duration::from_secs(3),
    )
    .await
    .map_err(|e| e.to_string())?;

    let gw = gateway_address.unwrap_or_else(|| conn.entity_logical_address);
    let mut transport = DoipTransport::new(conn);

    // Attempt to read standard VIN DID (0xF190) from gateway
    let vin = match transport.send_uds(gw, &build_read_dids(&[did::VIN])).await {
        Ok(resp) => parse_single_did_response(did::VIN, &resp)
            .ok()
            .map(|b| decode_ascii_did(&b)),
        Err(_) => None,
    };

    {
        let mut tx = state.transport.lock().await;
        *tx = Some(Box::new(transport));
    }

    let status = ConnectionStatus {
        connected: true,
        mode: "doip".into(),
        host: Some(format!("{}:{}", host.trim(), port)),
        vin,
        gateway_address: Some(gw),
    };
    *state.status.lock().await = status.clone();
    Ok(status)
}

#[tauri::command]
async fn disconnect(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    stop_active_logger(&state).await;
    *state.transport.lock().await = None;
    let status = ConnectionStatus::default();
    *state.status.lock().await = status.clone();
    Ok(status)
}

#[tauri::command]
async fn get_connection_status(state: State<'_, AppState>) -> Result<ConnectionStatus, String> {
    Ok(state.status.lock().await.clone())
}

#[tauri::command]
async fn scan_modules(
    state: State<'_, AppState>,
    addresses: Option<Vec<u16>>,
) -> Result<Vec<EcuModuleInfo>, String> {
    let default_addrs = vec![
        0x1001, 0x1630, 0x1401, 0x1A01, 0x1C01, 0x1010, 0x1020, 0x1030, 0x1040, 0x1050, 0x07E0,
        0x07E1, 0x07E2, 0x07E4,
    ];
    let scan_list = addresses.unwrap_or(default_addrs);

    let mut guard = state.transport.lock().await;
    let tx = guard
        .as_mut()
        .ok_or_else(|| "Not connected to a vehicle or simulator".to_string())?;

    let mut modules = Vec::new();

    for addr in scan_list {
        // Probe with standard DID 0xF197 (System Name) or 0xF187 (Part Number)
        let name = read_ascii_did(tx.as_mut(), addr, did::SYSTEM_NAME).await;
        let part = read_ascii_did(tx.as_mut(), addr, did::SPARE_PART_NUMBER).await;
        if name.is_none() && part.is_none() {
            continue;
        }
        let sw = read_ascii_did(tx.as_mut(), addr, did::ECU_SOFTWARE_VERSION)
            .await
            .unwrap_or_else(|| "—".into());
        let hw = read_ascii_did(tx.as_mut(), addr, did::ECU_HARDWARE_NUMBER)
            .await
            .unwrap_or_else(|| "—".into());

        let dtcs = match tx
            .send_uds(addr, &build_read_dtcs_by_status_mask(0xFF))
            .await
        {
            Ok(resp) => parse_read_dtcs_response(&resp).unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        modules.push(EcuModuleInfo {
            address: addr,
            address_hex: format!("0x{:04X}", addr),
            name: name.unwrap_or_else(|| format!("ECU 0x{:04X}", addr)),
            part_number: part.unwrap_or_else(|| "—".into()),
            sw_version: sw,
            hw_number: hw,
            dtc_count: dtcs.len(),
            dtcs,
        });
    }

    Ok(modules)
}

async fn read_ascii_did(tx: &mut dyn UdsTransport, addr: u16, requested_did: u16) -> Option<String> {
    let resp = tx.send_uds(addr, &build_read_dids(&[requested_did])).await.ok()?;
    let bytes = parse_single_did_response(requested_did, &resp).ok()?;
    let s = decode_ascii_did(&bytes);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[tauri::command]
async fn read_module_dtcs(
    state: State<'_, AppState>,
    address: u16,
) -> Result<Vec<DtcRecord>, String> {
    let mut guard = state.transport.lock().await;
    let tx = guard.as_mut().ok_or_else(|| "Not connected".to_string())?;
    let resp = tx
        .send_uds(address, &build_read_dtcs_by_status_mask(0xFF))
        .await
        .map_err(|e| e.to_string())?;
    parse_read_dtcs_response(&resp).map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_module_dtcs(state: State<'_, AppState>, address: u16) -> Result<(), String> {
    let mut guard = state.transport.lock().await;
    let tx = guard.as_mut().ok_or_else(|| "Not connected".to_string())?;
    let resp = tx
        .send_uds(address, &build_clear_dtcs(0xFF_FFFF))
        .await
        .map_err(|e| e.to_string())?;
    validate_uds_response(sid::CLEAR_DIAGNOSTIC_INFORMATION, &resp).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_default_channels() -> Vec<LogChannel> {
    default_channels()
}

#[tauri::command]
async fn start_logging(
    app: AppHandle,
    state: State<'_, AppState>,
    channels: Vec<LogChannel>,
    target_hz: f64,
    csv_path: Option<String>,
) -> Result<LoggerStats, String> {
    stop_active_logger(&state).await;

    if state.transport.lock().await.is_none() {
        return Err("Connect to a vehicle or simulator first".into());
    }

    let handle = spawn_logger_task(
        app,
        state.transport.clone(),
        channels,
        target_hz,
        csv_path,
    )?;

    let initial = handle.stats.lock().await.clone();
    *state.logger.lock().await = Some(handle);
    Ok(initial)
}

#[tauri::command]
async fn stop_logging(state: State<'_, AppState>) -> Result<LoggerStats, String> {
    Ok(stop_active_logger(&state).await)
}

#[tauri::command]
async fn get_logger_stats(state: State<'_, AppState>) -> Result<LoggerStats, String> {
    let guard = state.logger.lock().await;
    if let Some(handle) = guard.as_ref() {
        Ok(handle.stats.lock().await.clone())
    } else {
        Ok(LoggerStats::default())
    }
}

#[tauri::command]
async fn send_raw_uds(
    state: State<'_, AppState>,
    address: u16,
    hex_payload: String,
) -> Result<String, String> {
    let clean: String = hex_payload
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if clean.is_empty() || clean.len() % 2 != 0 {
        return Err("Provide an even number of hex characters (e.g. '22 F1 90')".into());
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let b = u8::from_str_radix(&clean[i..i + 2], 16)
            .map_err(|_| format!("Invalid hex byte '{}'", &clean[i..i + 2]))?;
        bytes.push(b);
    }

    let mut guard = state.transport.lock().await;
    let tx = guard.as_mut().ok_or_else(|| "Not connected".to_string())?;
    let resp = tx
        .send_uds(address, &bytes)
        .await
        .map_err(|e| e.to_string())?;

    Ok(resp
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" "))
}

async fn stop_active_logger(state: &State<'_, AppState>) -> LoggerStats {
    let handle = state.logger.lock().await.take();
    if let Some(h) = handle {
        h.stop_flag.store(true, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(25)).await;
        let mut st = h.stats.lock().await.clone();
        st.running = false;
        st
    } else {
        LoggerStats::default()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            discover_doip_vehicles,
            connect_simulator,
            connect_doip,
            disconnect,
            get_connection_status,
            scan_modules,
            read_module_dtcs,
            clear_module_dtcs,
            get_default_channels,
            start_logging,
            stop_logging,
            get_logger_stats,
            send_raw_uds,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DoIP Logger");
}

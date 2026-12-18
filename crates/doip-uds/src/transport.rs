use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::doip::{DoipConnection, VehicleAnnouncement};
use crate::error::{DiagError, NegativeResponseCode, Result};
use crate::uds::{did, sid, DtcRecord};

/// Async transport abstraction for sending UDS requests to an ECU logical address.
pub trait UdsTransport: Send + Sync {
    fn send_uds<'a>(
        &'a mut self,
        target_address: u16,
        request: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>>;
}

/// Real ISO 13400-2 TCP DoIP transport.
pub struct DoipTransport {
    conn: DoipConnection,
}

impl DoipTransport {
    pub fn new(conn: DoipConnection) -> Self {
        Self { conn }
    }

    pub fn entity_logical_address(&self) -> u16 {
        self.conn.entity_logical_address
    }
}

impl UdsTransport for DoipTransport {
    fn send_uds<'a>(
        &'a mut self,
        target_address: u16,
        request: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(async move { self.conn.send_uds(target_address, request).await })
    }
}

#[derive(Debug, Clone)]
struct SimEcu {
    name: String,
    part_number: String,
    sw_version: String,
    hw_number: String,
    dtcs: Vec<DtcRecord>,
}

/// Realistic multi-ECU DoIP/UDS simulator for desk testing without a live car.
/// Simulates a hybrid vehicle (CEM, ECM, CPM/Webasto, BECM, BCM, DIM) with live physics signals
/// and clearable DTCs.
pub struct SimulatorTransport {
    start: Instant,
    vin: String,
    ecus: Arc<Mutex<HashMap<u16, SimEcu>>>,
    simulated_latency: Duration,
}

impl SimulatorTransport {
    pub fn new() -> Self {
        let mut ecus = HashMap::new();
        ecus.insert(
            0x1001,
            SimEcu {
                name: "CEM (Central Electronic Module)".into(),
                part_number: "32287101-SIM".into(),
                sw_version: "SW-24.42.0".into(),
                hw_number: "HW-SPA-3.2".into(),
                dtcs: vec![DtcRecord::from_bytes(0xD1, 0x00, 0x87, 0x24)], // U1100-87 pending
            },
        );
        ecus.insert(
            0x1010,
            SimEcu {
                name: "ECM (Engine Control Module)".into(),
                part_number: "32294410-SIM".into(),
                sw_version: "SW-24.38.1".into(),
                hw_number: "HW-T8-2.0".into(),
                dtcs: vec![],
            },
        );
        ecus.insert(
            0x1020,
            SimEcu {
                name: "CPM (Combustion Preheater Module)".into(),
                part_number: "31497520-SIM".into(),
                sw_version: "SW-21.14.0".into(),
                hw_number: "HW-WBS-EVO".into(),
                dtcs: vec![
                    // Simulated coolant circulation pump fault & heater lockout
                    DtcRecord::from_bytes(0x90, 0xA2, 0x13, 0x2F), // B10A2-13 confirmed + warning
                    DtcRecord::from_bytes(0x90, 0xA9, 0x98, 0x2F), // B10A9-98 overheat lockout
                ],
            },
        );
        ecus.insert(
            0x1030,
            SimEcu {
                name: "BECM (Battery Energy Control Module)".into(),
                part_number: "32310030-SIM".into(),
                sw_version: "SW-24.40.2".into(),
                hw_number: "HW-HV-18KWH".into(),
                dtcs: vec![],
            },
        );
        ecus.insert(
            0x1040,
            SimEcu {
                name: "BCM (Brake Control Module)".into(),
                part_number: "32245040-SIM".into(),
                sw_version: "SW-23.19.0".into(),
                hw_number: "HW-ESP-9.1".into(),
                dtcs: vec![],
            },
        );
        ecus.insert(
            0x1050,
            SimEcu {
                name: "DIM (Driver Information Module)".into(),
                part_number: "32260050-SIM".into(),
                sw_version: "SW-24.42.0".into(),
                hw_number: "HW-TFT-12".into(),
                dtcs: vec![],
            },
        );

        Self {
            start: Instant::now(),
            vin: "YV1PWBMUDL1000SIM".into(),
            ecus: Arc::new(Mutex::new(ecus)),
            simulated_latency: Duration::from_micros(900),
        }
    }

    pub fn mock_announcement() -> VehicleAnnouncement {
        VehicleAnnouncement {
            ip: "127.0.0.1 (Simulator)".into(),
            vin: "YV1PWBMUDL1000SIM".into(),
            logical_address: 0x1001,
            eid: "00:1A:2B:3C:4D:5E".into(),
            gid: "AA:BB:CC:DD:EE:FF".into(),
            further_action: 0x00,
            vin_gid_sync_status: Some(0x00),
        }
    }

    fn sample_did(&self, target: u16, requested_did: u16) -> Option<Vec<u8>> {
        let t = self.start.elapsed().as_secs_f64();
        let ecus = self.ecus.lock().ok()?;
        let ecu = ecus.get(&target)?;

        match requested_did {
            did::VIN => Some(self.vin.as_bytes().to_vec()),
            did::SPARE_PART_NUMBER => Some(ecu.part_number.as_bytes().to_vec()),
            did::ECU_SOFTWARE_VERSION => Some(ecu.sw_version.as_bytes().to_vec()),
            did::ECU_HARDWARE_NUMBER => Some(ecu.hw_number.as_bytes().to_vec()),
            did::SYSTEM_NAME => Some(ecu.name.as_bytes().to_vec()),
            // Simulated high-speed live telemetry DIDs (2-byte unsigned big-endian)
            // 0xF40C: Engine RPM (0.25 rpm/bit)
            0xF40C => {
                let rpm = 1100.0 + 950.0 * (t * 0.55).sin() + 280.0 * (t * 1.9).cos();
                let raw = (rpm.max(0.0) * 4.0) as u16;
                Some(raw.to_be_bytes().to_vec())
            }
            // 0xF40D: Vehicle Speed (km/h, 1 byte)
            0xF40D => {
                let kph = (55.0 + 35.0 * (t * 0.25).sin()).clamp(0.0, 250.0) as u8;
                Some(vec![kph])
            }
            // 0xF405: Coolant Temperature (°C + 40, 1 byte)
            0xF405 => {
                let temp = (86.0 + 5.5 * (t * 0.12).sin()).clamp(-40.0, 215.0);
                Some(vec![(temp + 40.0) as u8])
            }
            // 0xF442: 12V Battery Voltage (mV, 2 bytes)
            0xF442 => {
                let mv = (14250.0 + 180.0 * (t * 0.8).sin() + 45.0 * (t * 5.2).cos()) as u16;
                Some(mv.to_be_bytes().to_vec())
            }
            // 0xF40B: Intake Manifold Pressure / Boost (kPa, 1 byte)
            0xF40B => {
                let kpa = (118.0 + 68.0 * (t * 0.55).sin().max(0.0) + 12.0 * (t * 2.1).cos())
                    .clamp(20.0, 255.0) as u8;
                Some(vec![kpa])
            }
            // 0xF411: Throttle Position (%, 0..255 -> 0..100%)
            0xF411 => {
                let pct = (32.0 + 28.0 * (t * 0.55).sin() + 8.0 * (t * 2.4).cos()).clamp(0.0, 100.0);
                Some(vec![(pct * 2.55) as u8])
            }
            // 0xD001: HV Battery SOC (0.01 %/bit, 2 bytes)
            0xD001 => {
                let soc = (74.5 - (t * 0.015) % 20.0).clamp(5.0, 100.0);
                Some(((soc * 100.0) as u16).to_be_bytes().to_vec())
            }
            // 0xD002: HV Battery Pack Current (signed 0.1 A/bit, 2 bytes)
            0xD002 => {
                let amps = 18.0 + 45.0 * (t * 0.45).sin() - 22.0 * (t * 1.1).cos();
                Some(((amps * 10.0) as i16).to_be_bytes().to_vec())
            }
            // 0xD010: CPM Heater Coolant Temp (°C + 40, 1 byte)
            0xD010 => {
                let temp = (64.0 + 12.0 * (t * 0.18).sin()).clamp(-40.0, 160.0);
                Some(vec![(temp + 40.0) as u8])
            }
            _ => None,
        }
    }
}

impl Default for SimulatorTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl UdsTransport for SimulatorTransport {
    fn send_uds<'a>(
        &'a mut self,
        target_address: u16,
        request: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(async move {
            tokio::time::sleep(self.simulated_latency).await;

            if request.is_empty() {
                return Err(DiagError::MalformedUds("Empty UDS request".into()));
            }

            {
                let ecus = self.ecus.lock().unwrap();
                if !ecus.contains_key(&target_address) {
                    return Err(DiagError::Timeout);
                }
            }

            let req_sid = request[0];
            match req_sid {
                sid::DIAGNOSTIC_SESSION_CONTROL => {
                    let session = request.get(1).copied().unwrap_or(0x01);
                    Ok(vec![0x50, session, 0x00, 0x32, 0x01, 0xF4])
                }
                sid::TESTER_PRESENT => Ok(vec![0x7E, 0x00]),
                sid::ECU_RESET => {
                    let sub = request.get(1).copied().unwrap_or(0x01);
                    Ok(vec![0x51, sub])
                }
                sid::READ_DATA_BY_IDENTIFIER => {
                    if request.len() < 3 || (request.len() - 1) % 2 != 0 {
                        return Ok(vec![
                            0x7F,
                            req_sid,
                            NegativeResponseCode::IncorrectMessageLengthOrInvalidFormat.as_u8(),
                        ]);
                    }
                    let mut resp = vec![0x62];
                    for pair in request[1..].chunks_exact(2) {
                        let requested_did = u16::from_be_bytes([pair[0], pair[1]]);
                        match self.sample_did(target_address, requested_did) {
                            Some(bytes) => {
                                resp.extend_from_slice(&pair);
                                resp.extend_from_slice(&bytes);
                            }
                            None => {
                                return Ok(vec![
                                    0x7F,
                                    req_sid,
                                    NegativeResponseCode::RequestOutOfRange.as_u8(),
                                ]);
                            }
                        }
                    }
                    Ok(resp)
                }
                sid::READ_DTC_INFORMATION => {
                    let sub = request.get(1).copied().unwrap_or(0x02);
                    let mask = request.get(2).copied().unwrap_or(0xFF);
                    if sub != 0x02 {
                        return Ok(vec![
                            0x7F,
                            req_sid,
                            NegativeResponseCode::SubFunctionNotSupported.as_u8(),
                        ]);
                    }
                    let ecus = self.ecus.lock().unwrap();
                    let ecu = ecus.get(&target_address).unwrap();
                    let mut resp = vec![0x59, 0x02, 0xFF];
                    for dtc in &ecu.dtcs {
                        if (dtc.status_mask & mask) != 0 {
                            resp.push(((dtc.raw_code >> 16) & 0xFF) as u8);
                            resp.push(((dtc.raw_code >> 8) & 0xFF) as u8);
                            resp.push((dtc.raw_code & 0xFF) as u8);
                            resp.push(dtc.status_mask);
                        }
                    }
                    Ok(resp)
                }
                sid::CLEAR_DIAGNOSTIC_INFORMATION => {
                    let mut ecus = self.ecus.lock().unwrap();
                    if let Some(ecu) = ecus.get_mut(&target_address) {
                        ecu.dtcs.clear();
                    }
                    Ok(vec![0x54])
                }
                _ => Ok(vec![
                    0x7F,
                    req_sid,
                    NegativeResponseCode::ServiceNotSupported.as_u8(),
                ]),
            }
        })
    }
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DataEncoding {
    U8,
    I8,
    U16Be,
    I16Be,
    U32Be,
}

impl DataEncoding {
    pub fn byte_len(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16Be | Self::I16Be => 2,
            Self::U32Be => 4,
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::U8 => bytes.first().map(|&b| b as f64),
            Self::I8 => bytes.first().map(|&b| (b as i8) as f64),
            Self::U16Be => {
                if bytes.len() >= 2 {
                    Some(u16::from_be_bytes([bytes[0], bytes[1]]) as f64)
                } else {
                    None
                }
            }
            Self::I16Be => {
                if bytes.len() >= 2 {
                    Some(i16::from_be_bytes([bytes[0], bytes[1]]) as f64)
                } else {
                    None
                }
            }
            Self::U32Be => {
                if bytes.len() >= 4 {
                    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64)
                } else {
                    None
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogChannel {
    pub id: String,
    pub name: String,
    pub ecu_address: u16,
    pub did: u16,
    pub encoding: DataEncoding,
    pub scale: f64,
    pub offset: f64,
    pub unit: String,
    pub color: String,
    pub enabled: bool,
}

impl LogChannel {
    pub fn decode_value(&self, raw: &[u8]) -> Option<f64> {
        let base = self.encoding.decode(raw)?;
        Some(base * self.scale + self.offset)
    }
}

/// Default standard OBD-II / ISO 14229-1 telemetry channels (Volvo SPA ECM 0x1630 + Simulator).
pub fn default_channels() -> Vec<LogChannel> {
    vec![
        LogChannel {
            id: "rpm".into(),
            name: "Engine RPM".into(),
            ecu_address: 0x1630,
            did: 0xF40C,
            encoding: DataEncoding::U16Be,
            scale: 0.25,
            offset: 0.0,
            unit: "rpm".into(),
            color: "#38bdf8".into(),
            enabled: true,
        },
        LogChannel {
            id: "speed".into(),
            name: "Vehicle Speed".into(),
            ecu_address: 0x1630,
            did: 0xF40D,
            encoding: DataEncoding::U8,
            scale: 1.0,
            offset: 0.0,
            unit: "km/h".into(),
            color: "#34d399".into(),
            enabled: true,
        },
        LogChannel {
            id: "boost".into(),
            name: "Intake Manifold Pressure".into(),
            ecu_address: 0x1630,
            did: 0xF40B,
            encoding: DataEncoding::U8,
            scale: 1.0,
            offset: 0.0,
            unit: "kPa".into(),
            color: "#a78bfa".into(),
            enabled: true,
        },
        LogChannel {
            id: "fuel_rail".into(),
            name: "Fuel Rail Pressure".into(),
            ecu_address: 0x1630,
            did: 0xF459,
            encoding: DataEncoding::U16Be,
            scale: 0.1,
            offset: 0.0,
            unit: "bar".into(),
            color: "#fb923c".into(),
            enabled: true,
        },
        LogChannel {
            id: "throttle".into(),
            name: "Throttle Position (Abs)".into(),
            ecu_address: 0x1630,
            did: 0xF411,
            encoding: DataEncoding::U8,
            scale: 100.0 / 255.0,
            offset: 0.0,
            unit: "%".into(),
            color: "#f472b6".into(),
            enabled: true,
        },
        LogChannel {
            id: "throttle_cmd".into(),
            name: "Commanded Throttle Actuator".into(),
            ecu_address: 0x1630,
            did: 0xF44C,
            encoding: DataEncoding::U8,
            scale: 100.0 / 255.0,
            offset: 0.0,
            unit: "%".into(),
            color: "#e879f9".into(),
            enabled: true,
        },
        LogChannel {
            id: "pedal_d".into(),
            name: "Accelerator Pedal D".into(),
            ecu_address: 0x1630,
            did: 0xF449,
            encoding: DataEncoding::U8,
            scale: 100.0 / 255.0,
            offset: 0.0,
            unit: "%".into(),
            color: "#22d3ee".into(),
            enabled: true,
        },
        LogChannel {
            id: "stft".into(),
            name: "Short-Term Fuel Trim".into(),
            ecu_address: 0x1630,
            did: 0xF406,
            encoding: DataEncoding::U8,
            scale: 100.0 / 128.0,
            offset: -100.0,
            unit: "%".into(),
            color: "#fb7185".into(),
            enabled: true,
        },
        LogChannel {
            id: "timing".into(),
            name: "Ignition Timing Advance".into(),
            ecu_address: 0x1630,
            did: 0xF40E,
            encoding: DataEncoding::U8,
            scale: 0.5,
            offset: -64.0,
            unit: "°".into(),
            color: "#facc15".into(),
            enabled: true,
        },
        LogChannel {
            id: "battery_12v".into(),
            name: "ECM Control Voltage".into(),
            ecu_address: 0x1630,
            did: 0xF442,
            encoding: DataEncoding::U16Be,
            scale: 0.001,
            offset: 0.0,
            unit: "V".into(),
            color: "#fde047".into(),
            enabled: false,
        },
        LogChannel {
            id: "throttle_rel".into(),
            name: "Relative Throttle Position".into(),
            ecu_address: 0x1630,
            did: 0xF445,
            encoding: DataEncoding::U8,
            scale: 100.0 / 255.0,
            offset: 0.0,
            unit: "%".into(),
            color: "#c084fc".into(),
            enabled: false,
        },
        LogChannel {
            id: "ltft".into(),
            name: "Long-Term Fuel Trim".into(),
            ecu_address: 0x1630,
            did: 0xF407,
            encoding: DataEncoding::U8,
            scale: 100.0 / 128.0,
            offset: -100.0,
            unit: "%".into(),
            color: "#f97316".into(),
            enabled: false,
        },
        LogChannel {
            id: "cmd_lambda".into(),
            name: "Commanded Lambda".into(),
            ecu_address: 0x1630,
            did: 0xF444,
            encoding: DataEncoding::U16Be,
            scale: 2.0 / 65535.0,
            offset: 0.0,
            unit: "λ".into(),
            color: "#a3e635".into(),
            enabled: false,
        },
        LogChannel {
            id: "actual_torque".into(),
            name: "Actual Engine Torque".into(),
            ecu_address: 0x1630,
            did: 0xF462,
            encoding: DataEncoding::U8,
            scale: 1.0,
            offset: -125.0,
            unit: "%".into(),
            color: "#38bdf8".into(),
            enabled: false,
        },
        LogChannel {
            id: "maf".into(),
            name: "MAF Air Flow".into(),
            ecu_address: 0x1630,
            did: 0xF410,
            encoding: DataEncoding::U16Be,
            scale: 0.01,
            offset: 0.0,
            unit: "g/s".into(),
            color: "#60a5fa".into(),
            enabled: false,
        },
        LogChannel {
            id: "coolant".into(),
            name: "Engine Coolant Temp".into(),
            ecu_address: 0x1630,
            did: 0xF405,
            encoding: DataEncoding::U8,
            scale: 1.0,
            offset: -40.0,
            unit: "°C".into(),
            color: "#fb923c".into(),
            enabled: false,
        },
        LogChannel {
            id: "hv_soc".into(),
            name: "HV Battery SOC".into(),
            ecu_address: 0x1030,
            did: 0xD001,
            encoding: DataEncoding::U16Be,
            scale: 0.01,
            offset: 0.0,
            unit: "%".into(),
            color: "#2dd4bf".into(),
            enabled: false,
        },
        LogChannel {
            id: "hv_current".into(),
            name: "HV Pack Current".into(),
            ecu_address: 0x1030,
            did: 0xD002,
            encoding: DataEncoding::I16Be,
            scale: 0.1,
            offset: 0.0,
            unit: "A".into(),
            color: "#fb7185".into(),
            enabled: false,
        },
        LogChannel {
            id: "cpm_temp".into(),
            name: "CPM Heater Coolant Temp".into(),
            ecu_address: 0x1020,
            did: 0xD010,
            encoding: DataEncoding::U8,
            scale: 1.0,
            offset: -40.0,
            unit: "°C".into(),
            color: "#60a5fa".into(),
            enabled: false,
        },
    ]
}

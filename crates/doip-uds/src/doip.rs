use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use bytes::{BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::timeout;

use crate::error::{DiagError, Result};

/// Standard ISO 13400-2 TCP/UDP port for DoIP.
pub const DOIP_PORT: u16 = 13400;
/// ISO 13400-2:2012 protocol version.
pub const DOIP_PROTOCOL_VERSION: u8 = 0x02;
/// Generic version for vehicle identification broadcast requests.
pub const DOIP_GENERIC_VERSION: u8 = 0xFF;
/// Header length in bytes (version + inverse + payload_type + payload_len).
pub const DOIP_HEADER_LEN: usize = 8;
/// Safety cap on incoming DoIP payload size (1 MiB).
pub const MAX_DOIP_PAYLOAD: usize = 1024 * 1024;

/// ISO 13400-2 DoIP payload types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadType {
    GenericNegativeAck,
    VehicleIdentificationRequest,
    VehicleIdentificationRequestWithEid,
    VehicleIdentificationRequestWithVin,
    VehicleAnnouncementMessage,
    RoutingActivationRequest,
    RoutingActivationResponse,
    AliveCheckRequest,
    AliveCheckResponse,
    EntityStatusRequest,
    EntityStatusResponse,
    PowerModeInfoRequest,
    PowerModeInfoResponse,
    DiagnosticMessage,
    DiagnosticMessagePositiveAck,
    DiagnosticMessageNegativeAck,
    Unknown(u16),
}

impl From<u16> for PayloadType {
    fn from(v: u16) -> Self {
        match v {
            0x0000 => Self::GenericNegativeAck,
            0x0001 => Self::VehicleIdentificationRequest,
            0x0002 => Self::VehicleIdentificationRequestWithEid,
            0x0003 => Self::VehicleIdentificationRequestWithVin,
            0x0004 => Self::VehicleAnnouncementMessage,
            0x0005 => Self::RoutingActivationRequest,
            0x0006 => Self::RoutingActivationResponse,
            0x0007 => Self::AliveCheckRequest,
            0x0008 => Self::AliveCheckResponse,
            0x4001 => Self::EntityStatusRequest,
            0x4002 => Self::EntityStatusResponse,
            0x4003 => Self::PowerModeInfoRequest,
            0x4004 => Self::PowerModeInfoResponse,
            0x8001 => Self::DiagnosticMessage,
            0x8002 => Self::DiagnosticMessagePositiveAck,
            0x8003 => Self::DiagnosticMessageNegativeAck,
            other => Self::Unknown(other),
        }
    }
}

impl PayloadType {
    pub fn as_u16(self) -> u16 {
        match self {
            Self::GenericNegativeAck => 0x0000,
            Self::VehicleIdentificationRequest => 0x0001,
            Self::VehicleIdentificationRequestWithEid => 0x0002,
            Self::VehicleIdentificationRequestWithVin => 0x0003,
            Self::VehicleAnnouncementMessage => 0x0004,
            Self::RoutingActivationRequest => 0x0005,
            Self::RoutingActivationResponse => 0x0006,
            Self::AliveCheckRequest => 0x0007,
            Self::AliveCheckResponse => 0x0008,
            Self::EntityStatusRequest => 0x4001,
            Self::EntityStatusResponse => 0x4002,
            Self::PowerModeInfoRequest => 0x4003,
            Self::PowerModeInfoResponse => 0x4004,
            Self::DiagnosticMessage => 0x8001,
            Self::DiagnosticMessagePositiveAck => 0x8002,
            Self::DiagnosticMessageNegativeAck => 0x8003,
            Self::Unknown(v) => v,
        }
    }
}

/// Raw ISO 13400-2 DoIP frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoipFrame {
    pub version: u8,
    pub payload_type: PayloadType,
    pub payload: Vec<u8>,
}

impl DoipFrame {
    pub fn new(payload_type: PayloadType, payload: Vec<u8>) -> Self {
        Self {
            version: DOIP_PROTOCOL_VERSION,
            payload_type,
            payload,
        }
    }

    pub fn with_version(version: u8, payload_type: PayloadType, payload: Vec<u8>) -> Self {
        Self {
            version,
            payload_type,
            payload,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut buf = BytesMut::with_capacity(DOIP_HEADER_LEN + self.payload.len());
        buf.put_u8(self.version);
        buf.put_u8(!self.version);
        buf.put_u16(self.payload_type.as_u16());
        buf.put_u32(self.payload.len() as u32);
        buf.put_slice(&self.payload);
        buf.to_vec()
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < DOIP_HEADER_LEN {
            return Err(DiagError::PayloadTooShort {
                expected: DOIP_HEADER_LEN,
                actual: data.len(),
            });
        }
        let version = data[0];
        let inverse = data[1];
        if (version ^ inverse) != 0xFF {
            return Err(DiagError::InvalidDoipHeader { version, inverse });
        }
        let payload_type = PayloadType::from(u16::from_be_bytes([data[2], data[3]]));
        let payload_len = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
        if payload_len > MAX_DOIP_PAYLOAD {
            return Err(DiagError::PayloadTooLarge(payload_len));
        }
        if data.len() < DOIP_HEADER_LEN + payload_len {
            return Err(DiagError::PayloadTooShort {
                expected: DOIP_HEADER_LEN + payload_len,
                actual: data.len(),
            });
        }
        Ok(Self {
            version,
            payload_type,
            payload: data[DOIP_HEADER_LEN..DOIP_HEADER_LEN + payload_len].to_vec(),
        })
    }
}

/// Discovered DoIP vehicle entity (ISO 13400-2 Vehicle Announcement).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VehicleAnnouncement {
    pub ip: String,
    pub vin: String,
    pub logical_address: u16,
    pub eid: String,
    pub gid: String,
    pub further_action: u8,
    pub vin_gid_sync_status: Option<u8>,
}

impl VehicleAnnouncement {
    pub fn parse(ip: IpAddr, payload: &[u8]) -> Result<Self> {
        // 17 (VIN) + 2 (LA) + 6 (EID) + 6 (GID) + 1 (Further Action) = 32 bytes (+ optional 1 byte sync)
        if payload.len() < 32 {
            return Err(DiagError::PayloadTooShort {
                expected: 32,
                actual: payload.len(),
            });
        }
        let vin = String::from_utf8_lossy(&payload[0..17])
            .trim_matches('\0')
            .trim()
            .to_string();
        let logical_address = u16::from_be_bytes([payload[17], payload[18]]);
        let eid = hex_colon(&payload[19..25]);
        let gid = hex_colon(&payload[25..31]);
        let further_action = payload[31];
        let vin_gid_sync_status = payload.get(32).copied();

        Ok(Self {
            ip: ip.to_string(),
            vin,
            logical_address,
            eid,
            gid,
            further_action,
            vin_gid_sync_status,
        })
    }
}

fn hex_colon(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(":")
}

/// Broadcasts an ISO 13400-2 Vehicle Identification Request over UDP port 13400
/// and collects any responding DoIP gateways within `wait`.
pub async fn discover_vehicles(
    broadcast_addr: Option<Ipv4Addr>,
    wait: Duration,
) -> Result<Vec<VehicleAnnouncement>> {
    let socket = UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)).await?;
    socket.set_broadcast(true)?;

    let req = DoipFrame::with_version(
        DOIP_GENERIC_VERSION,
        PayloadType::VehicleIdentificationRequest,
        Vec::new(),
    )
    .encode();

    let target = SocketAddr::new(
        IpAddr::V4(broadcast_addr.unwrap_or(Ipv4Addr::BROADCAST)),
        DOIP_PORT,
    );
    socket.send_to(&req, target).await?;

    let mut found = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    let mut buf = [0u8; 512];

    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = deadline - now;
        match timeout(remaining, socket.recv_from(&mut buf)).await {
            Ok(Ok((n, src))) => {
                if let Ok(frame) = DoipFrame::decode(&buf[..n]) {
                    if frame.payload_type == PayloadType::VehicleAnnouncementMessage {
                        if let Ok(ann) = VehicleAnnouncement::parse(src.ip(), &frame.payload) {
                            if !found.iter().any(|v: &VehicleAnnouncement| v.ip == ann.ip && v.logical_address == ann.logical_address) {
                                found.push(ann);
                            }
                        }
                    }
                }
            }
            Ok(Err(_)) | Err(_) => break,
        }
    }

    Ok(found)
}

/// Async TCP DoIP connection (ISO 13400-2).
pub struct DoipConnection {
    stream: TcpStream,
    pub client_logical_address: u16,
    pub entity_logical_address: u16,
    pub io_timeout: Duration,
}

impl DoipConnection {
    /// Connects to a DoIP gateway over TCP and performs ISO 13400-2 Routing Activation.
    pub async fn connect(
        host: &str,
        port: u16,
        client_logical_address: u16,
        activation_type: u8,
        io_timeout: Duration,
    ) -> Result<Self> {
        let addr = format!("{}:{}", host, port);
        let stream = timeout(io_timeout, TcpStream::connect(&addr))
            .await
            .map_err(|_| DiagError::Timeout)??;
        // Disable Nagle's algorithm for low-latency high-speed polling.
        let _ = stream.set_nodelay(true);

        let mut conn = Self {
            stream,
            client_logical_address,
            entity_logical_address: 0,
            io_timeout,
        };

        conn.activate_routing(activation_type).await?;
        Ok(conn)
    }

    async fn activate_routing(&mut self, activation_type: u8) -> Result<()> {
        let mut payload = BytesMut::with_capacity(7);
        payload.put_u16(self.client_logical_address);
        payload.put_u8(activation_type);
        payload.put_u32(0x0000_0000); // ISO reserved bytes

        let req = DoipFrame::new(PayloadType::RoutingActivationRequest, payload.to_vec());
        self.write_frame(&req).await?;

        let resp = self.read_frame().await?;
        match resp.payload_type {
            PayloadType::RoutingActivationResponse => {
                if resp.payload.len() < 5 {
                    return Err(DiagError::PayloadTooShort {
                        expected: 5,
                        actual: resp.payload.len(),
                    });
                }
                let entity_addr = u16::from_be_bytes([resp.payload[2], resp.payload[3]]);
                let response_code = resp.payload[4];
                // 0x10 = Routing successfully activated
                if response_code != 0x10 {
                    return Err(DiagError::RoutingActivationRejected(response_code));
                }
                self.entity_logical_address = entity_addr;
                Ok(())
            }
            PayloadType::GenericNegativeAck => {
                let code = resp.payload.first().copied().unwrap_or(0xFF);
                Err(DiagError::GenericNack(code))
            }
            _ => Err(DiagError::MalformedUds(format!(
                "Unexpected DoIP payload during routing activation: {:?}",
                resp.payload_type
            ))),
        }
    }

    pub async fn write_frame(&mut self, frame: &DoipFrame) -> Result<()> {
        let encoded = frame.encode();
        timeout(self.io_timeout, self.stream.write_all(&encoded))
            .await
            .map_err(|_| DiagError::Timeout)??;
        Ok(())
    }

    pub async fn read_frame(&mut self) -> Result<DoipFrame> {
        let mut hdr = [0u8; DOIP_HEADER_LEN];
        timeout(self.io_timeout, self.stream.read_exact(&mut hdr))
            .await
            .map_err(|_| DiagError::Timeout)??;

        let version = hdr[0];
        let inverse = hdr[1];
        if (version ^ inverse) != 0xFF {
            return Err(DiagError::InvalidDoipHeader { version, inverse });
        }
        let payload_type = PayloadType::from(u16::from_be_bytes([hdr[2], hdr[3]]));
        let payload_len = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        if payload_len > MAX_DOIP_PAYLOAD {
            return Err(DiagError::PayloadTooLarge(payload_len));
        }

        let mut payload = vec![0u8; payload_len];
        if payload_len > 0 {
            timeout(self.io_timeout, self.stream.read_exact(&mut payload))
                .await
                .map_err(|_| DiagError::Timeout)??;
        }

        Ok(DoipFrame {
            version,
            payload_type,
            payload,
        })
    }

    /// Sends a UDS diagnostic request to `target_address` and waits for the corresponding
    /// UDS response payload, automatically handling DoIP ACKs, Alive Checks, and UDS 0x78 ResponsePending.
    pub async fn send_uds(&mut self, target_address: u16, uds_request: &[u8]) -> Result<Vec<u8>> {
        let mut payload = BytesMut::with_capacity(4 + uds_request.len());
        payload.put_u16(self.client_logical_address);
        payload.put_u16(target_address);
        payload.put_slice(uds_request);

        let frame = DoipFrame::new(PayloadType::DiagnosticMessage, payload.to_vec());
        self.write_frame(&frame).await?;

        loop {
            let resp = self.read_frame().await?;
            match resp.payload_type {
                PayloadType::DiagnosticMessagePositiveAck => {
                    // Gateway accepted our diagnostic message; now wait for ECU response.
                    continue;
                }
                PayloadType::DiagnosticMessageNegativeAck => {
                    let code = resp.payload.get(4).copied().unwrap_or(0xFF);
                    return Err(DiagError::DiagnosticNack(code));
                }
                PayloadType::AliveCheckRequest => {
                    let mut alive_payload = BytesMut::with_capacity(2);
                    alive_payload.put_u16(self.client_logical_address);
                    let alive_resp =
                        DoipFrame::new(PayloadType::AliveCheckResponse, alive_payload.to_vec());
                    self.write_frame(&alive_resp).await?;
                    continue;
                }
                PayloadType::DiagnosticMessage => {
                    if resp.payload.len() < 5 {
                        return Err(DiagError::PayloadTooShort {
                            expected: 5,
                            actual: resp.payload.len(),
                        });
                    }
                    let src = u16::from_be_bytes([resp.payload[0], resp.payload[1]]);
                    let uds_data = &resp.payload[4..];
                    if src != target_address {
                        // Ignore diagnostic messages from unrelated ECUs while waiting.
                        continue;
                    }
                    // Handle ISO 14229-1 NRC 0x78 (requestCorrectlyReceived-ResponsePending)
                    if uds_data.len() >= 3 && uds_data[0] == 0x7F && uds_data[2] == 0x78 {
                        continue;
                    }
                    return Ok(uds_data.to_vec());
                }
                PayloadType::GenericNegativeAck => {
                    let code = resp.payload.first().copied().unwrap_or(0xFF);
                    return Err(DiagError::GenericNack(code));
                }
                _ => continue,
            }
        }
    }
}

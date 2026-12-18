use serde::{Deserialize, Serialize};

use crate::error::{DiagError, NegativeResponseCode, Result};

/// Standard ISO 14229-1 UDS Service Identifiers (SID).
pub mod sid {
    pub const DIAGNOSTIC_SESSION_CONTROL: u8 = 0x10;
    pub const ECU_RESET: u8 = 0x11;
    pub const CLEAR_DIAGNOSTIC_INFORMATION: u8 = 0x14;
    pub const READ_DTC_INFORMATION: u8 = 0x19;
    pub const READ_DATA_BY_IDENTIFIER: u8 = 0x22;
    pub const TESTER_PRESENT: u8 = 0x3E;
    pub const NEGATIVE_RESPONSE: u8 = 0x7F;
}

/// Standard ISO 14229-1 identification Data Identifiers (DIDs).
pub mod did {
    pub const ACTIVE_DIAGNOSTIC_SESSION: u16 = 0xF186;
    pub const SPARE_PART_NUMBER: u16 = 0xF187;
    pub const ECU_SOFTWARE_NUMBER: u16 = 0xF188;
    pub const ECU_SOFTWARE_VERSION: u16 = 0xF189;
    pub const SYSTEM_SUPPLIER_ID: u16 = 0xF18A;
    pub const VIN: u16 = 0xF190;
    pub const ECU_HARDWARE_NUMBER: u16 = 0xF191;
    pub const SYSTEM_NAME: u16 = 0xF197;
}

/// Standard UDS Diagnostic Session types (0x10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DiagnosticSession {
    Default = 0x01,
    Programming = 0x02,
    Extended = 0x03,
}

/// Standard UDS ECU Reset types (0x11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResetType {
    HardReset = 0x01,
    KeyOffOnReset = 0x02,
    SoftReset = 0x03,
}

/// Parsed ISO 14229-1 Diagnostic Trouble Code (DTC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DtcRecord {
    /// Standard formatted code, e.g. "P0117", "U0100", "B10A2", "C0034".
    pub code: String,
    /// Raw 24-bit DTC identifier (high, mid, low).
    pub raw_code: u32,
    /// Raw status byte (ISO 14229-1 Annex D.2).
    pub status_mask: u8,
    pub test_failed: bool,
    pub pending: bool,
    pub confirmed: bool,
    pub warning_indicator: bool,
}

impl DtcRecord {
    pub fn from_bytes(b0: u8, b1: u8, b2: u8, status: u8) -> Self {
        let prefix = match (b0 >> 6) & 0x03 {
            0 => 'P',
            1 => 'C',
            2 => 'B',
            _ => 'U',
        };
        let d1 = (b0 >> 4) & 0x03;
        let d2 = b0 & 0x0F;
        let d3 = (b1 >> 4) & 0x0F;
        let d4 = b1 & 0x0F;
        // Include FTB (Failure Type Byte) if non-zero (standard ISO 14229 3-byte DTC format)
        let code = if b2 == 0 {
            format!("{}{:X}{:X}{:X}{:X}", prefix, d1, d2, d3, d4)
        } else {
            format!("{}{:X}{:X}{:X}{:X}-{:02X}", prefix, d1, d2, d3, d4, b2)
        };
        let raw_code = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        Self {
            code,
            raw_code,
            status_mask: status,
            test_failed: (status & 0x01) != 0,
            pending: (status & 0x04) != 0,
            confirmed: (status & 0x08) != 0,
            warning_indicator: (status & 0x80) != 0,
        }
    }
}

/// Validates a UDS response against the expected request SID and checks for 0x7F Negative Responses.
pub fn validate_uds_response<'a>(request_sid: u8, response: &'a [u8]) -> Result<&'a [u8]> {
    if response.is_empty() {
        return Err(DiagError::MalformedUds("Empty UDS response".into()));
    }
    if response[0] == sid::NEGATIVE_RESPONSE {
        let service = response.get(1).copied().unwrap_or(request_sid);
        let nrc = NegativeResponseCode::from(response.get(2).copied().unwrap_or(0x10));
        return Err(DiagError::UdsNegativeResponse { service, nrc });
    }
    let expected_positive = request_sid.wrapping_add(0x40);
    if response[0] != expected_positive {
        return Err(DiagError::UnexpectedResponseSid {
            expected: expected_positive,
            actual: response[0],
        });
    }
    Ok(&response[1..])
}

/// Builds a UDS DiagnosticSessionControl (0x10) request.
pub fn build_session_control(session: DiagnosticSession) -> Vec<u8> {
    vec![sid::DIAGNOSTIC_SESSION_CONTROL, session as u8]
}

/// Builds a UDS TesterPresent (0x3E) request.
pub fn build_tester_present(suppress_positive_response: bool) -> Vec<u8> {
    let sub = if suppress_positive_response { 0x80 } else { 0x00 };
    vec![sid::TESTER_PRESENT, sub]
}

/// Builds a UDS EcuReset (0x11) request.
pub fn build_ecu_reset(reset_type: ResetType) -> Vec<u8> {
    vec![sid::ECU_RESET, reset_type as u8]
}

/// Builds a UDS ReadDataByIdentifier (0x22) request supporting one or more DIDs
/// in a single request frame (ideal for high-speed data logging).
pub fn build_read_dids(dids: &[u16]) -> Vec<u8> {
    let mut req = Vec::with_capacity(1 + dids.len() * 2);
    req.push(sid::READ_DATA_BY_IDENTIFIER);
    for &d in dids {
        req.extend_from_slice(&d.to_be_bytes());
    }
    req
}

/// Parses a single-DID ReadDataByIdentifier (0x62) response payload.
pub fn parse_single_did_response(expected_did: u16, response: &[u8]) -> Result<Vec<u8>> {
    let body = validate_uds_response(sid::READ_DATA_BY_IDENTIFIER, response)?;
    if body.len() < 2 {
        return Err(DiagError::MalformedUds("0x62 response shorter than DID".into()));
    }
    let did = u16::from_be_bytes([body[0], body[1]]);
    if did != expected_did {
        return Err(DiagError::MalformedUds(format!(
            "DID mismatch: expected 0x{:04X}, got 0x{:04X}",
            expected_did, did
        )));
    }
    Ok(body[2..].to_vec())
}

/// Parses a batched multi-DID ReadDataByIdentifier (0x62) response where each requested DID
/// has a known byte length `(did, byte_len)`.
pub fn parse_multi_did_response(
    expected_dids_with_lens: &[(u16, usize)],
    response: &[u8],
) -> Result<Vec<(u16, Vec<u8>)>> {
    let body = validate_uds_response(sid::READ_DATA_BY_IDENTIFIER, response)?;
    let mut offset = 0usize;
    let mut out = Vec::with_capacity(expected_dids_with_lens.len());

    for &(expected_did, len) in expected_dids_with_lens {
        if offset + 2 + len > body.len() {
            return Err(DiagError::MalformedUds(format!(
                "Truncated multi-DID response at DID 0x{:04X}",
                expected_did
            )));
        }
        let actual_did = u16::from_be_bytes([body[offset], body[offset + 1]]);
        if actual_did != expected_did {
            return Err(DiagError::MalformedUds(format!(
                "Multi-DID mismatch at offset {}: expected 0x{:04X}, got 0x{:04X}",
                offset, expected_did, actual_did
            )));
        }
        offset += 2;
        out.push((actual_did, body[offset..offset + len].to_vec()));
        offset += len;
    }

    Ok(out)
}

/// Builds a UDS ReadDTCInformation (0x19 0x02 <status_mask>) request.
pub fn build_read_dtcs_by_status_mask(status_mask: u8) -> Vec<u8> {
    vec![sid::READ_DTC_INFORMATION, 0x02, status_mask]
}

/// Parses a UDS ReadDTCInformation (0x59 0x02) response into `DtcRecord`s.
pub fn parse_read_dtcs_response(response: &[u8]) -> Result<Vec<DtcRecord>> {
    let body = validate_uds_response(sid::READ_DTC_INFORMATION, response)?;
    if body.len() < 2 {
        return Err(DiagError::MalformedUds("0x59 response too short".into()));
    }
    if body[0] != 0x02 {
        return Err(DiagError::MalformedUds(format!(
            "Unexpected ReadDTC subfunction 0x{:02X}",
            body[0]
        )));
    }
    // body[1] = DTCStatusAvailabilityMask
    let records_bytes = &body[2..];
    let mut dtcs = Vec::new();
    for chunk in records_bytes.chunks_exact(4) {
        dtcs.push(DtcRecord::from_bytes(chunk[0], chunk[1], chunk[2], chunk[3]));
    }
    Ok(dtcs)
}

/// Builds a UDS ClearDiagnosticInformation (0x14) request.
/// `group_of_dtc = 0xFFFFFF` clears all DTC groups.
pub fn build_clear_dtcs(group_of_dtc: u32) -> Vec<u8> {
    vec![
        sid::CLEAR_DIAGNOSTIC_INFORMATION,
        ((group_of_dtc >> 16) & 0xFF) as u8,
        ((group_of_dtc >> 8) & 0xFF) as u8,
        (group_of_dtc & 0xFF) as u8,
    ]
}

/// Helper to decode an ASCII identification DID cleanly.
pub fn decode_ascii_did(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_string()
}

pub mod doip;
pub mod error;
pub mod transport;
pub mod uds;

pub use doip::{discover_vehicles, DoipConnection, DoipFrame, PayloadType, VehicleAnnouncement, DOIP_PORT};
pub use error::{DiagError, NegativeResponseCode, Result};
pub use transport::{DoipTransport, SimulatorTransport, UdsTransport};
pub use uds::{
    build_clear_dtcs, build_ecu_reset, build_read_dids, build_read_dtcs_by_status_mask,
    build_session_control, build_tester_present, decode_ascii_did, did, parse_multi_did_response,
    parse_read_dtcs_response, parse_single_did_response, sid, validate_uds_response,
    DiagnosticSession, DtcRecord, ResetType,
};

/// High-level async UDS client over any `UdsTransport` (real DoIP or Simulator).
pub struct UdsClient<T: UdsTransport> {
    transport: T,
}

impl<T: UdsTransport> UdsClient<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn into_inner(self) -> T {
        self.transport
    }

    pub async fn send_raw(&mut self, target: u16, request: &[u8]) -> Result<Vec<u8>> {
        self.transport.send_uds(target, request).await
    }

    pub async fn set_session(&mut self, target: u16, session: DiagnosticSession) -> Result<()> {
        let req = build_session_control(session);
        let resp = self.transport.send_uds(target, &req).await?;
        validate_uds_response(sid::DIAGNOSTIC_SESSION_CONTROL, &resp)?;
        Ok(())
    }

    pub async fn tester_present(&mut self, target: u16) -> Result<()> {
        let req = build_tester_present(false);
        let resp = self.transport.send_uds(target, &req).await?;
        validate_uds_response(sid::TESTER_PRESENT, &resp)?;
        Ok(())
    }

    pub async fn read_did(&mut self, target: u16, requested_did: u16) -> Result<Vec<u8>> {
        let req = build_read_dids(&[requested_did]);
        let resp = self.transport.send_uds(target, &req).await?;
        parse_single_did_response(requested_did, &resp)
    }

    pub async fn read_dids_batched(
        &mut self,
        target: u16,
        dids_with_lens: &[(u16, usize)],
    ) -> Result<Vec<(u16, Vec<u8>)>> {
        let dids: Vec<u16> = dids_with_lens.iter().map(|(d, _)| *d).collect();
        let req = build_read_dids(&dids);
        let resp = self.transport.send_uds(target, &req).await?;
        parse_multi_did_response(dids_with_lens, &resp)
    }

    pub async fn read_dtcs(&mut self, target: u16, status_mask: u8) -> Result<Vec<DtcRecord>> {
        let req = build_read_dtcs_by_status_mask(status_mask);
        let resp = self.transport.send_uds(target, &req).await?;
        parse_read_dtcs_response(&resp)
    }

    pub async fn clear_dtcs(&mut self, target: u16) -> Result<()> {
        let req = build_clear_dtcs(0xFF_FFFF);
        let resp = self.transport.send_uds(target, &req).await?;
        validate_uds_response(sid::CLEAR_DIAGNOSTIC_INFORMATION, &resp)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn doip_frame_roundtrip() {
        let frame = DoipFrame::new(PayloadType::DiagnosticMessage, vec![0x0E, 0x80, 0x10, 0x01, 0x22, 0xF1, 0x90]);
        let encoded = frame.encode();
        assert_eq!(encoded[0], 0x02);
        assert_eq!(encoded[1], 0xFD);
        let decoded = DoipFrame::decode(&encoded).unwrap();
        assert_eq!(decoded, frame);
    }

    #[test]
    fn doip_frame_rejects_bad_inverse_version() {
        let bad = vec![0x02, 0x02, 0x80, 0x01, 0x00, 0x00, 0x00, 0x00];
        assert!(matches!(
            DoipFrame::decode(&bad),
            Err(DiagError::InvalidDoipHeader { .. })
        ));
    }

    #[test]
    fn vehicle_announcement_parses() {
        let mut payload = Vec::new();
        payload.extend_from_slice(b"YV1PWBMUDL1000123");
        payload.extend_from_slice(&0x1001u16.to_be_bytes());
        payload.extend_from_slice(&[0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
        payload.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
        payload.push(0x00);
        payload.push(0x00);

        let ann = VehicleAnnouncement::parse(IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1)), &payload).unwrap();
        assert_eq!(ann.vin, "YV1PWBMUDL1000123");
        assert_eq!(ann.logical_address, 0x1001);
        assert_eq!(ann.eid, "01:02:03:04:05:06");
    }

    #[test]
    fn dtc_decoding_formats_standard_codes() {
        let p = DtcRecord::from_bytes(0x01, 0x17, 0x00, 0x08);
        assert_eq!(p.code, "P0117");
        assert!(p.confirmed);

        let b = DtcRecord::from_bytes(0x90, 0xA2, 0x13, 0x89);
        assert_eq!(b.code, "B10A2-13");
        assert!(b.warning_indicator);
        assert!(b.test_failed);
    }

    #[tokio::test]
    async fn simulator_reads_and_clears_cpm_dtcs_and_batches_dids() {
        let mut client = UdsClient::new(SimulatorTransport::new());

        let vin_bytes = client.read_did(0x1001, did::VIN).await.unwrap();
        assert_eq!(decode_ascii_did(&vin_bytes), "YV1PWBMUDL1000SIM");

        let cpm_dtcs = client.read_dtcs(0x1020, 0xFF).await.unwrap();
        assert_eq!(cpm_dtcs.len(), 2);

        client.clear_dtcs(0x1020).await.unwrap();
        let after_clear = client.read_dtcs(0x1020, 0xFF).await.unwrap();
        assert!(after_clear.is_empty());

        let batched = client
            .read_dids_batched(0x1010, &[(0xF40C, 2), (0xF40D, 1), (0xF405, 1)])
            .await
            .unwrap();
        assert_eq!(batched.len(), 3);
        assert_eq!(batched[0].0, 0xF40C);
        assert_eq!(batched[0].1.len(), 2);
    }
}

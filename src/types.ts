export interface ConnectionStatus {
  connected: boolean;
  mode: "disconnected" | "simulator" | "doip" | string;
  host: string | null;
  vin: string | null;
  gateway_address: number | null;
}

export interface VehicleAnnouncement {
  ip: string;
  vin: string;
  logical_address: number;
  eid: string;
  gid: string;
  further_action: number;
  vin_gid_sync_status: number | null;
}

export interface DtcRecord {
  code: string;
  raw_code: number;
  status_mask: number;
  test_failed: boolean;
  pending: boolean;
  confirmed: boolean;
  warning_indicator: boolean;
}

export interface EcuModuleInfo {
  address: number;
  address_hex: string;
  name: string;
  part_number: string;
  sw_version: string;
  hw_number: string;
  dtc_count: number;
  dtcs: DtcRecord[];
}

export type DataEncoding = "u8" | "i8" | "u16_be" | "i16_be" | "u32_be";

export interface LogChannel {
  id: string;
  name: string;
  ecu_address: number;
  did: number;
  encoding: DataEncoding;
  scale: number;
  offset: number;
  unit: string;
  color: string;
  enabled: boolean;
}

export interface LoggerSample {
  seq: number;
  elapsed_ms: number;
  timestamp_iso: string;
  values: Record<string, number>;
  cycle_ms: number;
  actual_hz: number;
}

export interface LoggerStats {
  running: boolean;
  total_samples: number;
  error_count: number;
  actual_hz: number;
  avg_cycle_ms: number;
  csv_path: string | null;
}

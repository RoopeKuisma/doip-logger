# DoIP Logger

Open-source macOS/cross-platform desktop application and standalone Rust library for **ISO 13400-2 (DoIP)** and **ISO 14229-1 (UDS)** automotive diagnostics and high-speed data logging.

## Workspace Layout

- `crates/doip-uds` — Standalone async (`tokio`) Rust crate implementing ISO 13400-2 DoIP framing, UDP vehicle discovery, TCP Routing Activation, ISO 14229-1 UDS services (including batched multi-DID `0x22` reads and `0x19 0x02` DTC decoding), and a multi-ECU `SimulatorTransport`.
- `src-tauri` — Tauri v2 Rust backend with a high-speed multi-DID polling loop and buffered CSV disk writer.
- `src` — React + TypeScript UI featuring a 60fps HTML5 `<canvas>` live telemetry chart, ECU module inventory & DTC scanner, and raw UDS hex console.

## Features

- **ENET / DoIP Discovery & Connection:** Broadcasts ISO 13400 UDP Vehicle Identification Requests (port 13400) or connects directly by gateway IP with `TCP_NODELAY` enabled.
- **High-Speed Multi-DID Data Logger:** Groups enabled channels by ECU logical address and packs multiple DIDs into single UDS `ReadDataByIdentifier` (`0x22`) requests (with automatic single-DID fallback), configurable from 10 Hz up to Max Speed, with live CSV recording.
- **ECU Module Inventory & DTC Scanner:** Reads standard ISO 14229-1 identification DIDs (`0xF197`, `0xF187`, `0xF189`, `0xF191`) and reads/clears standard DTCs (`0x19 0x02` / `0x14`).
- **Built-in Simulator Mode:** Test high-speed logging, CSV export, and DTC scanning at your desk without connecting to a vehicle.

## Getting Started

Prerequisites: Rust (`cargo`) and Node.js (`npm`).

```bash
npm install
npm run tauri dev
```

### Run Protocol Unit Tests

```bash
cargo test -p doip-uds
```

## License

MIT

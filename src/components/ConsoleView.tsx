import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Send } from "lucide-react";

interface ConsoleEntry {
  ts: string;
  dir: "TX" | "RX" | "ERR";
  addr: string;
  data: string;
}

interface ConsoleViewProps {
  connected: boolean;
}

const PRESETS = [
  { label: "Read VIN (22 F1 90)", addr: "1001", hex: "22 F1 90" },
  { label: "Read DTCs (19 02 FF)", addr: "1020", hex: "19 02 FF" },
  { label: "TesterPresent (3E 00)", addr: "1001", hex: "3E 00" },
  { label: "Engine RPM (22 F4 0C)", addr: "1010", hex: "22 F4 0C" },
];

export const ConsoleView: React.FC<ConsoleViewProps> = ({ connected }) => {
  const [addrHex, setAddrHex] = useState("1001");
  const [payloadHex, setPayloadHex] = useState("22 F1 90");
  const [entries, setEntries] = useState<ConsoleEntry[]>([]);
  const [sending, setSending] = useState(false);

  const send = async (e: React.FormEvent) => {
    e.preventDefault();
    const addr = parseInt(addrHex.replace(/^0x/i, ""), 16);
    if (Number.isNaN(addr)) return;
    const addrLabel = `0x${addr.toString(16).toUpperCase().padStart(4, "0")}`;
    const ts = new Date().toISOString().slice(11, 23);

    setEntries((prev) => [...prev, { ts, dir: "TX", addr: addrLabel, data: payloadHex.trim().toUpperCase() }]);
    setSending(true);
    try {
      const resp = await invoke<string>("send_raw_uds", {
        address: addr,
        hexPayload: payloadHex,
      });
      setEntries((prev) => [
        ...prev,
        { ts: new Date().toISOString().slice(11, 23), dir: "RX", addr: addrLabel, data: resp },
      ]);
    } catch (err) {
      setEntries((prev) => [
        ...prev,
        { ts: new Date().toISOString().slice(11, 23), dir: "ERR", addr: addrLabel, data: String(err) },
      ]);
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="card">
      <div className="card-header">
        <div>
          <h3 className="card-title">Raw ISO 14229-1 UDS Console</h3>
          <span style={{ color: "var(--muted)", fontSize: 12 }}>
            Send standard UDS hex frames over the active DoIP or Simulator transport
          </span>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {PRESETS.map((p) => (
            <button
              key={p.label}
              className="btn"
              onClick={() => {
                setAddrHex(p.addr);
                setPayloadHex(p.hex);
              }}
            >
              {p.label}
            </button>
          ))}
        </div>
      </div>

      <form onSubmit={send} style={{ display: "flex", gap: 8, marginBottom: 12 }}>
        <input
          className="input mono"
          style={{ width: 100 }}
          placeholder="ECU Hex"
          value={addrHex}
          onChange={(e) => setAddrHex(e.target.value)}
        />
        <input
          className="input mono"
          style={{ flex: 1 }}
          placeholder="UDS Hex Payload (e.g. 22 F1 90)"
          value={payloadHex}
          onChange={(e) => setPayloadHex(e.target.value)}
        />
        <button className="btn btn-primary" disabled={!connected || sending} type="submit">
          <Send size={13} /> Send
        </button>
      </form>

      <div className="console-log mono">
        {entries.length === 0 ? (
          <span style={{ color: "var(--muted)" }}>No UDS frames exchanged yet.</span>
        ) : (
          entries.map((en, i) => (
            <div key={i}>
              <span style={{ color: "var(--muted)" }}>[{en.ts}] </span>
              <span
                style={{
                  color:
                    en.dir === "TX"
                      ? "var(--accent)"
                      : en.dir === "RX"
                      ? "var(--green)"
                      : "var(--red)",
                  fontWeight: 600,
                }}
              >
                {en.dir}
              </span>{" "}
              <span style={{ color: "var(--amber)" }}>{en.addr}</span> {en.data}
            </div>
          ))
        )}
      </div>
    </div>
  );
};

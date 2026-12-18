import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CheckCircle2, RefreshCw, ShieldAlert, Trash2 } from "lucide-react";
import { EcuModuleInfo } from "../types";

interface ModulesViewProps {
  connected: boolean;
  onError: (msg: string) => void;
}

export const ModulesView: React.FC<ModulesViewProps> = ({ connected, onError }) => {
  const [modules, setModules] = useState<EcuModuleInfo[]>([]);
  const [scanning, setScanning] = useState(false);
  const [customAddrs, setCustomAddrs] = useState("");
  const [busyAddr, setBusyAddr] = useState<number | null>(null);

  const handleScan = async () => {
    setScanning(true);
    try {
      let addresses: number[] | null = null;
      if (customAddrs.trim()) {
        addresses = customAddrs
          .split(/[,\s]+/)
          .filter(Boolean)
          .map((s) => parseInt(s.replace(/^0x/i, ""), 16))
          .filter((n) => !Number.isNaN(n));
      }
      const found = await invoke<EcuModuleInfo[]>("scan_modules", { addresses });
      setModules(found);
    } catch (e) {
      onError(String(e));
    } finally {
      setScanning(false);
    }
  };

  const handleClearDtcs = async (addr: number) => {
    setBusyAddr(addr);
    try {
      await invoke("clear_module_dtcs", { address: addr });
      const updated = await invoke<EcuModuleInfo["dtcs"]>("read_module_dtcs", {
        address: addr,
      });
      setModules((prev) =>
        prev.map((m) =>
          m.address === addr
            ? { ...m, dtcs: updated, dtc_count: updated.length }
            : m
        )
      );
    } catch (e) {
      onError(String(e));
    } finally {
      setBusyAddr(null);
    }
  };

  const totalDtcs = modules.reduce((acc, m) => acc + m.dtc_count, 0);

  return (
    <div className="card">
      <div className="card-header">
        <div>
          <h3 className="card-title">ECU Module Inventory & Standard DTC Scanner</h3>
          <span style={{ color: "var(--muted)", fontSize: 12 }}>
            Queries ISO 14229-1 identification DIDs (<span className="mono">0xF197 / 0xF187 / 0xF189</span>) and DTCs (<span className="mono">0x19 0x02</span>)
          </span>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            className="input mono"
            style={{ width: 220 }}
            placeholder="Custom hex addrs (optional)"
            value={customAddrs}
            onChange={(e) => setCustomAddrs(e.target.value)}
          />
          <button
            className="btn btn-primary"
            disabled={!connected || scanning}
            onClick={handleScan}
          >
            <RefreshCw size={14} className={scanning ? "spin" : ""} />
            {scanning ? "Scanning..." : "Scan Modules"}
          </button>
        </div>
      </div>

      {modules.length === 0 ? (
        <div style={{ padding: "28px 12px", textAlign: "center", color: "var(--muted)" }}>
          {connected
            ? 'Click "Scan Modules" to probe ECUs and read stored DTCs.'
            : "Connect to a DoIP vehicle or start Simulator Mode to scan modules."}
        </div>
      ) : (
        <>
          <div style={{ marginBottom: 12, display: "flex", gap: 10 }}>
            <span className="badge badge-ok">{modules.length} ECUs Responding</span>
            <span className={`badge ${totalDtcs > 0 ? "badge-err" : "badge-ok"}`}>
              {totalDtcs} Total DTC{totalDtcs === 1 ? "" : "s"}
            </span>
          </div>

          <table className="table">
            <thead>
              <tr>
                <th>Address</th>
                <th>Module</th>
                <th>Part Number</th>
                <th>SW / HW</th>
                <th>DTCs</th>
                <th style={{ textAlign: "right" }}>Actions</th>
              </tr>
            </thead>
            <tbody>
              {modules.map((m) => (
                <React.Fragment key={m.address}>
                  <tr>
                    <td className="mono" style={{ color: "var(--accent)" }}>
                      {m.address_hex}
                    </td>
                    <td style={{ fontWeight: 500 }}>{m.name}</td>
                    <td className="mono">{m.part_number}</td>
                    <td className="mono" style={{ color: "var(--muted)", fontSize: 12 }}>
                      {m.sw_version} / {m.hw_number}
                    </td>
                    <td>
                      {m.dtc_count === 0 ? (
                        <span className="badge badge-ok">
                          <CheckCircle2 size={12} style={{ marginRight: 4 }} />
                          Clean
                        </span>
                      ) : (
                        <span className="badge badge-err">
                          <ShieldAlert size={12} style={{ marginRight: 4 }} />
                          {m.dtc_count} Fault{m.dtc_count === 1 ? "" : "s"}
                        </span>
                      )}
                    </td>
                    <td style={{ textAlign: "right" }}>
                      <button
                        className="btn btn-danger"
                        disabled={m.dtc_count === 0 || busyAddr === m.address}
                        onClick={() => handleClearDtcs(m.address)}
                      >
                        <Trash2 size={12} />
                        {busyAddr === m.address ? "Clearing..." : "Clear DTCs"}
                      </button>
                    </td>
                  </tr>
                  {m.dtcs.length > 0 && (
                    <tr>
                      <td colSpan={6} style={{ background: "var(--bg)", padding: "8px 16px" }}>
                        {m.dtcs.map((d) => (
                          <div
                            key={`${m.address}-${d.code}-${d.status_mask}`}
                            style={{
                              display: "flex",
                              alignItems: "center",
                              gap: 10,
                              padding: "4px 0",
                            }}
                          >
                            <span className="mono" style={{ fontWeight: 600, color: "var(--red)" }}>
                              {d.code}
                            </span>
                            <span className="mono" style={{ fontSize: 11, color: "var(--muted)" }}>
                              status=0x{d.status_mask.toString(16).toUpperCase().padStart(2, "0")}
                            </span>
                            {d.confirmed && <span className="badge badge-err">Confirmed</span>}
                            {d.pending && <span className="badge badge-warn">Pending</span>}
                            {d.test_failed && <span className="badge badge-err">Active</span>}
                            {d.warning_indicator && <span className="badge badge-warn">MIL</span>}
                          </div>
                        ))}
                      </td>
                    </tr>
                  )}
                </React.Fragment>
              ))}
            </tbody>
          </table>
        </>
      )}
    </div>
  );
};

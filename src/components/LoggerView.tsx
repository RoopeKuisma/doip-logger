import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";
import { FileSpreadsheet, Play, Plus, Square, Trash2 } from "lucide-react";
import { DataEncoding, LogChannel, LoggerSample, LoggerStats } from "../types";
import { LiveChart } from "./LiveChart";

interface LoggerViewProps {
  connected: boolean;
  onError: (msg: string) => void;
}

const MAX_BUFFER_SAMPLES = 4000;

export const LoggerView: React.FC<LoggerViewProps> = ({ connected, onError }) => {
  const [channels, setChannels] = useState<LogChannel[]>([]);
  const [targetHz, setTargetHz] = useState<number>(50);
  const [windowSeconds, setWindowSeconds] = useState<number>(15);
  const [csvPath, setCsvPath] = useState<string | null>(null);
  const [stats, setStats] = useState<LoggerStats>({
    running: false,
    total_samples: 0,
    error_count: 0,
    actual_hz: 0,
    avg_cycle_ms: 0,
    csv_path: null,
  });
  const [latestValues, setLatestValues] = useState<Record<string, number>>({});
  const samplesRef = useRef<LoggerSample[]>([]);

  // Custom channel form
  const [showAdd, setShowAdd] = useState(false);
  const [newName, setNewName] = useState("");
  const [newEcu, setNewEcu] = useState("1010");
  const [newDid, setNewDid] = useState("F40C");
  const [newEnc, setNewEnc] = useState<DataEncoding>("u16_be");
  const [newScale, setNewScale] = useState("1");
  const [newOffset, setNewOffset] = useState("0");
  const [newUnit, setNewUnit] = useState("");

  useEffect(() => {
    invoke<LogChannel[]>("get_default_channels")
      .then(setChannels)
      .catch((e) => onError(String(e)));
  }, [onError]);

  useEffect(() => {
    let lastUiUpdate = 0;
    const unlistenSample = listen<LoggerSample>("logger-sample", (event) => {
      const sample = event.payload;
      const buf = samplesRef.current;
      buf.push(sample);
      if (buf.length > MAX_BUFFER_SAMPLES) {
        buf.splice(0, buf.length - MAX_BUFFER_SAMPLES);
      }

      // Throttle React state updates to ~15fps while canvas renders at 60fps
      const now = performance.now();
      if (now - lastUiUpdate > 66) {
        lastUiUpdate = now;
        setLatestValues(sample.values);
        setStats((prev) => ({
          ...prev,
          running: true,
          total_samples: sample.seq,
          actual_hz: sample.actual_hz,
          avg_cycle_ms: sample.cycle_ms,
        }));
      }
    });

    const unlistenStopped = listen<LoggerStats>("logger-stopped", (event) => {
      setStats(event.payload);
    });

    return () => {
      unlistenSample.then((fn) => fn());
      unlistenStopped.then((fn) => fn());
    };
  }, []);

  const pickCsvFile = async () => {
    try {
      const path = await save({
        title: "Save High-Speed DoIP Log as CSV",
        defaultPath: `doip-log-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.csv`,
        filters: [{ name: "CSV", extensions: ["csv"] }],
      });
      if (path) setCsvPath(path);
    } catch (e) {
      onError(String(e));
    }
  };

  const handleStart = async () => {
    try {
      samplesRef.current = [];
      setLatestValues({});
      const res = await invoke<LoggerStats>("start_logging", {
        channels,
        targetHz,
        csvPath,
      });
      setStats(res);
    } catch (e) {
      onError(String(e));
    }
  };

  const handleStop = async () => {
    try {
      const res = await invoke<LoggerStats>("stop_logging");
      setStats(res);
    } catch (e) {
      onError(String(e));
    }
  };

  const toggleChannel = (id: string) => {
    if (stats.running) return;
    setChannels((prev) =>
      prev.map((c) => (c.id === id ? { ...c, enabled: !c.enabled } : c))
    );
  };

  const addCustomChannel = (e: React.FormEvent) => {
    e.preventDefault();
    const ecu = parseInt(newEcu.replace(/^0x/i, ""), 16);
    const did = parseInt(newDid.replace(/^0x/i, ""), 16);
    if (Number.isNaN(ecu) || Number.isNaN(did) || !newName.trim()) {
      onError("Enter a valid channel name, hex ECU address, and hex DID.");
      return;
    }
    const palette = ["#38bdf8", "#34d399", "#fb923c", "#facc15", "#a78bfa", "#f472b6", "#2dd4bf"];
    const ch: LogChannel = {
      id: `custom_${Date.now()}`,
      name: newName.trim(),
      ecu_address: ecu,
      did,
      encoding: newEnc,
      scale: parseFloat(newScale) || 1,
      offset: parseFloat(newOffset) || 0,
      unit: newUnit.trim() || "raw",
      color: palette[channels.length % palette.length],
      enabled: true,
    };
    setChannels((prev) => [...prev, ch]);
    setNewName("");
    setShowAdd(false);
  };

  const enabledChannels = channels.filter((c) => c.enabled);

  return (
    <>
      <div className="card">
        <div className="card-header" style={{ marginBottom: 10 }}>
          <div>
            <h3 className="card-title">High-Speed UDS Data Logger</h3>
            <span style={{ color: "var(--muted)", fontSize: 12 }}>
              Packs multiple DIDs per ECU into batched ISO 14229-1 <span className="mono">0x22</span> frames with zero-stall CSV streaming
            </span>
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <select
              className="select"
              value={targetHz}
              disabled={stats.running}
              onChange={(e) => setTargetHz(Number(e.target.value))}
            >
              <option value={10}>10 Hz</option>
              <option value={25}>25 Hz</option>
              <option value={50}>50 Hz</option>
              <option value={100}>100 Hz</option>
              <option value={0}>Max Speed</option>
            </select>

            <select
              className="select"
              value={windowSeconds}
              onChange={(e) => setWindowSeconds(Number(e.target.value))}
            >
              <option value={10}>10s window</option>
              <option value={15}>15s window</option>
              <option value={30}>30s window</option>
              <option value={60}>60s window</option>
            </select>

            <button
              className="btn"
              disabled={stats.running}
              onClick={pickCsvFile}
              title="Choose a CSV file to record samples directly to disk"
            >
              <FileSpreadsheet size={14} />
              {csvPath ? "CSV Set" : "Record CSV..."}
            </button>

            {csvPath && !stats.running && (
              <button
                className="btn"
                onClick={() => setCsvPath(null)}
                title="Clear CSV output path"
              >
                <Trash2 size={13} />
              </button>
            )}

            {!stats.running ? (
              <button
                className="btn btn-primary"
                disabled={!connected || enabledChannels.length === 0}
                onClick={handleStart}
              >
                <Play size={14} /> Start Logging
              </button>
            ) : (
              <button className="btn btn-danger" onClick={handleStop}>
                <Square size={14} /> Stop
              </button>
            )}
          </div>
        </div>

        <div className="kpi-grid">
          <div className="kpi">
            <div className="kpi-label">Actual Rate</div>
            <div className="kpi-value mono" style={{ color: "var(--accent)" }}>
              {stats.actual_hz.toFixed(1)} Hz
            </div>
          </div>
          <div className="kpi">
            <div className="kpi-label">Cycle Latency</div>
            <div className="kpi-value mono">{stats.avg_cycle_ms.toFixed(2)} ms</div>
          </div>
          <div className="kpi">
            <div className="kpi-label">Samples Captured</div>
            <div className="kpi-value mono">{stats.total_samples.toLocaleString()}</div>
          </div>
          <div className="kpi">
            <div className="kpi-label">CSV Recording</div>
            <div
              className="kpi-value mono"
              style={{
                fontSize: 13,
                marginTop: 7,
                color: csvPath ? "var(--green)" : "var(--muted)",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
              title={csvPath ?? "Live view only (not writing to disk)"}
            >
              {csvPath ? csvPath.split("/").pop() : "Memory only"}
            </div>
          </div>
        </div>
      </div>

      <div className="logger-grid">
        <div className="card">
          <div className="card-header">
            <h3 className="card-title">Channels ({enabledChannels.length}/{channels.length})</h3>
            <button
              className="btn"
              disabled={stats.running}
              onClick={() => setShowAdd((s) => !s)}
            >
              <Plus size={13} /> Custom DID
            </button>
          </div>

          {showAdd && (
            <form
              onSubmit={addCustomChannel}
              style={{
                display: "grid",
                gridTemplateColumns: "1fr 1fr",
                gap: 6,
                marginBottom: 10,
                padding: 10,
                borderRadius: 8,
                background: "var(--bg)",
                border: "1px solid var(--border)",
              }}
            >
              <input
                className="input"
                style={{ gridColumn: "1 / -1" }}
                placeholder="Channel Name (e.g. Oil Temp)"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
              />
              <input
                className="input mono"
                placeholder="ECU Hex (1010)"
                value={newEcu}
                onChange={(e) => setNewEcu(e.target.value)}
              />
              <input
                className="input mono"
                placeholder="DID Hex (F45C)"
                value={newDid}
                onChange={(e) => setNewDid(e.target.value)}
              />
              <select
                className="select"
                value={newEnc}
                onChange={(e) => setNewEnc(e.target.value as DataEncoding)}
              >
                <option value="u8">u8 (1B)</option>
                <option value="i8">i8 (1B)</option>
                <option value="u16_be">u16 BE (2B)</option>
                <option value="i16_be">i16 BE (2B)</option>
                <option value="u32_be">u32 BE (4B)</option>
              </select>
              <input
                className="input"
                placeholder="Unit (°C, V...)"
                value={newUnit}
                onChange={(e) => setNewUnit(e.target.value)}
              />
              <input
                className="input mono"
                placeholder="Scale (1.0)"
                value={newScale}
                onChange={(e) => setNewScale(e.target.value)}
              />
              <input
                className="input mono"
                placeholder="Offset (0)"
                value={newOffset}
                onChange={(e) => setNewOffset(e.target.value)}
              />
              <button
                type="submit"
                className="btn btn-primary"
                style={{ gridColumn: "1 / -1", justifyContent: "center" }}
              >
                Add Channel
              </button>
            </form>
          )}

          <div style={{ maxHeight: 420, overflowY: "auto" }}>
            {channels.map((ch) => (
              <div
                key={ch.id}
                className={`channel-row ${ch.enabled ? "enabled" : ""}`}
                onClick={() => toggleChannel(ch.id)}
                style={{ cursor: stats.running ? "default" : "pointer" }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                  <input
                    type="checkbox"
                    checked={ch.enabled}
                    disabled={stats.running}
                    onChange={() => {}}
                  />
                  <span className="color-swatch" style={{ background: ch.color }} />
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 500, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {ch.name}
                    </div>
                    <div className="mono" style={{ fontSize: 11, color: "var(--muted)" }}>
                      ECU 0x{ch.ecu_address.toString(16).toUpperCase().padStart(4, "0")} · DID 0x
                      {ch.did.toString(16).toUpperCase().padStart(4, "0")}
                    </div>
                  </div>
                </div>
                <span className="mono" style={{ fontSize: 11, color: "var(--muted)" }}>
                  {ch.unit}
                </span>
              </div>
            ))}
          </div>
        </div>

        <div className="card">
          <div className="card-header">
            <h3 className="card-title">Live Telemetry</h3>
            <span style={{ fontSize: 11, color: "var(--muted)" }}>
              Per-channel auto-scaled traces
            </span>
          </div>

          <div className="readout-grid">
            {enabledChannels.map((ch) => {
              const val = latestValues[ch.id];
              return (
                <div
                  key={ch.id}
                  className="readout-tile"
                  style={{ borderLeftColor: ch.color }}
                >
                  <div style={{ fontSize: 11, color: "var(--muted)" }}>{ch.name}</div>
                  <div className="mono" style={{ fontSize: 18, fontWeight: 600, marginTop: 2 }}>
                    {val !== undefined ? val.toFixed(2) : "—"}
                    <span style={{ fontSize: 11, color: "var(--muted)", marginLeft: 4 }}>
                      {ch.unit}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>

          <LiveChart
            channels={channels}
            samplesRef={samplesRef}
            windowSeconds={windowSeconds}
          />
        </div>
      </div>
    </>
  );
};

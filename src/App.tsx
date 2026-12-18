import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  Cpu,
  Plug,
  Radio,
  Terminal,
  Unplug,
  X,
} from "lucide-react";
import { ConnectionStatus, VehicleAnnouncement } from "./types";
import { LoggerView } from "./components/LoggerView";
import { ModulesView } from "./components/ModulesView";
import { ConsoleView } from "./components/ConsoleView";

type Tab = "logger" | "modules" | "console";

export const App: React.FC = () => {
  const [tab, setTab] = useState<Tab>("logger");
  const [status, setStatus] = useState<ConnectionStatus>({
    connected: false,
    mode: "disconnected",
    host: null,
    vin: null,
    gateway_address: null,
  });
  const [doipHost, setDoipHost] = useState("169.254.0.1");
  const [discovered, setDiscovered] = useState<VehicleAnnouncement[]>([]);
  const [discovering, setDiscovering] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleDiscover = async () => {
    setDiscovering(true);
    setError(null);
    try {
      const vehicles = await invoke<VehicleAnnouncement[]>("discover_doip_vehicles", {
        broadcastIp: null,
      });
      setDiscovered(vehicles);
      if (vehicles.length > 0) {
        setDoipHost(vehicles[0].ip);
      } else {
        setError("No DoIP gateways responded on UDP 13400. Check ENET link or use Simulator Mode.");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setDiscovering(false);
    }
  };

  const handleConnectDoip = async () => {
    setConnecting(true);
    setError(null);
    try {
      const st = await invoke<ConnectionStatus>("connect_doip", {
        host: doipHost,
        port: 13400,
        clientAddress: 0x0e80,
        gatewayAddress: null,
      });
      setStatus(st);
    } catch (e) {
      setError(String(e));
    } finally {
      setConnecting(false);
    }
  };

  const handleConnectSim = async () => {
    setConnecting(true);
    setError(null);
    try {
      const st = await invoke<ConnectionStatus>("connect_simulator");
      setStatus(st);
    } catch (e) {
      setError(String(e));
    } finally {
      setConnecting(false);
    }
  };

  const handleDisconnect = async () => {
    try {
      const st = await invoke<ConnectionStatus>("disconnect");
      setStatus(st);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <Activity size={18} color="#38bdf8" />
          <span>DoIP Logger</span>
          <span className="brand-badge">ISO 13400 · UDS</span>
        </div>

        <div className="conn-controls">
          {!status.connected ? (
            <>
              <button
                className="btn"
                disabled={discovering || connecting}
                onClick={handleDiscover}
                title="Broadcast ISO 13400 UDP Vehicle Identification Request"
              >
                <Radio size={13} />
                {discovering ? "Discovering..." : "Discover ENET"}
              </button>
              <input
                className="input mono"
                style={{ width: 135 }}
                value={doipHost}
                onChange={(e) => setDoipHost(e.target.value)}
                placeholder="Gateway IP"
              />
              <button
                className="btn btn-primary"
                disabled={connecting}
                onClick={handleConnectDoip}
              >
                <Plug size={13} /> Connect DoIP
              </button>
              <button
                className="btn btn-success"
                disabled={connecting}
                onClick={handleConnectSim}
              >
                Simulator Mode
              </button>
            </>
          ) : (
            <button className="btn btn-danger" onClick={handleDisconnect}>
              <Unplug size={13} /> Disconnect
            </button>
          )}

          <div className="status-pill">
            <span
              className={`dot ${
                status.mode === "doip"
                  ? "connected"
                  : status.mode === "simulator"
                  ? "sim"
                  : ""
              }`}
            />
            <span className="mono">
              {status.connected
                ? `${status.mode.toUpperCase()} · ${status.vin ?? status.host ?? "Connected"}`
                : "Disconnected"}
            </span>
          </div>
        </div>
      </header>

      <div className="workspace">
        <aside className="sidebar">
          <button
            className={`nav-btn ${tab === "logger" ? "active" : ""}`}
            onClick={() => setTab("logger")}
          >
            <Activity size={15} /> High-Speed Logger
          </button>
          <button
            className={`nav-btn ${tab === "modules" ? "active" : ""}`}
            onClick={() => setTab("modules")}
          >
            <Cpu size={15} /> Modules & DTCs
          </button>
          <button
            className={`nav-btn ${tab === "console" ? "active" : ""}`}
            onClick={() => setTab("console")}
          >
            <Terminal size={15} /> UDS Console
          </button>

          {discovered.length > 0 && !status.connected && (
            <div style={{ marginTop: "auto", padding: "8px 4px" }}>
              <div style={{ fontSize: 11, color: "var(--muted)", marginBottom: 6 }}>
                DISCOVERED GATEWAYS
              </div>
              {discovered.map((v) => (
                <button
                  key={`${v.ip}-${v.logical_address}`}
                  className="btn"
                  style={{ width: "100%", justifyContent: "flex-start", marginBottom: 4 }}
                  onClick={() => setDoipHost(v.ip)}
                >
                  <span className="mono">{v.ip}</span>
                </button>
              ))}
            </div>
          )}
        </aside>

        <main className="content">
          {error && (
            <div className="error-banner">
              <span>{error}</span>
              <button
                onClick={() => setError(null)}
                style={{ background: "none", border: "none", color: "inherit", cursor: "pointer" }}
              >
                <X size={14} />
              </button>
            </div>
          )}

          {tab === "logger" && (
            <LoggerView connected={status.connected} onError={setError} />
          )}
          {tab === "modules" && (
            <ModulesView connected={status.connected} onError={setError} />
          )}
          {tab === "console" && <ConsoleView connected={status.connected} />}
        </main>
      </div>
    </div>
  );
};

import { useEffect, useState, useRef } from 'react';
import { DeviceTab, DeviceView } from './components/DeviceView';
import type { StudioTool } from './components/Studio';
import { TitleBar } from './components/TitleBar';
import { LogsScreen } from './components/LogsScreen';
import { ViewLogsLink } from './components/ViewLogsLink';
import { getStripChanges } from './stripChanges';
import { useColorChoices } from './useColorChoices';
import { VirtualLabel } from './components/VirtualLabel';
import { VIRTUAL_STRIP } from './virtualStrip';
import { Wifi, Lock, Mail, Loader2, LogOut, Sparkles, Search, Plus, Trash2, RefreshCw, ChevronLeft, Settings } from 'lucide-react';
import { invoke } from './invoke';
import { listen } from '@tauri-apps/api/event';
import { isEnabled, enable, disable } from '@tauri-apps/plugin-autostart';

interface DeviceInfo {
  ip: string;
  nickname: string;
  model: string | null;
  connected: boolean;
  /** The app does not log in to this strip again until the user asks for it. */
  login_refused: boolean;
  /** Only exists in the app, to try it without a strip. */
  is_virtual: boolean;
  device_on: boolean | null;
  brightness: number | null;
}

export default function App() {
  const [loggedIn, setLoggedIn] = useState(false);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState('');
  const [warning, setWarning] = useState('');

  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [rememberMe, setRememberMe] = useState(false);
  const [deviceIp, setDeviceIp] = useState('');
  const [scanning, setScanning] = useState(false);
  const [discoveredDevices, setDiscoveredDevices] = useState<string[]>([]);

  // Multi-device state
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [selectedDevice, setSelectedDevice] = useState<string | null>(null);
  const [view, setView] = useState<'devices' | DeviceTab>('devices');
  const [showAddDevice, setShowAddDevice] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [showLogs, setShowLogs] = useState(false);
  const [hasUnreadErrors, setHasUnreadErrors] = useState(false);
  const [autoStart, setAutoStart] = useState(false);

  const [studioTool, setStudioTool] = useState<StudioTool>('color');
  const colorChoices = useColorChoices(selectedDevice, studioTool === 'paint');
  const latestLoad = useRef(0);

  /** The last Reconnect of each strip by IP address. */
  const [reconnects, setReconnects] = useState<Record<string, { running: boolean; error: string }>>({});

  const loadDevices = async (): Promise<DeviceInfo[]> => {
    latestLoad.current += 1;
    const thisLoad = latestLoad.current;
    try {
      const data: { devices: DeviceInfo[] } = await invoke('list_devices');
      // Listing an unreachable strip is slow, and must not replace a newer list
      if (thisLoad === latestLoad.current) setDevices(data.devices);
      if (data.devices.length > 0) {
        setSelectedDevice(current => current ?? data.devices[0].ip);
      }
      return data.devices;
    } catch (err) {
      console.error('Failed to load devices:', err);
      return [];
    }
  };

  useEffect(() => {
    // Load auth status
    invoke<{ authenticated: boolean; connected: boolean }>('auth_status')
      .then(async (statusData) => {
        if (statusData.authenticated) {
          setLoggedIn(true);
          await loadDevices();
        }
      })
      .catch(() => {})
      .finally(() => setLoading(false));

    // Load auto-start setting
    isEnabled().then(setAutoStart).catch(() => {});

    // Load saved credentials
    invoke<{ email: string; rememberMe: boolean }>('get_saved_credentials')
      .then((creds) => {
        setEmail(creds.email);
        setRememberMe(creds.rememberMe);
      })
      .catch(() => {});

    // Saved devices connect in the background
    const listening = listen('devices-reconnected', loadDevices);
    return () => { listening.then(stopListening => stopListening()); };
  }, []);

  // Poll for new errors, and open the Logs screen on the "open-logs" event.
  useEffect(() => {
    let stopped = false;
    const checkErrors = () => {
      invoke<boolean>('has_unread_errors')
        .then(has => { if (!stopped) setHasUnreadErrors(has); })
        .catch(() => {});
    };
    checkErrors();
    const timer = setInterval(checkErrors, 2000);
    const onOpenLogs = () => setShowLogs(true);
    window.addEventListener('open-logs', onOpenLogs);
    return () => {
      stopped = true;
      clearInterval(timer);
      window.removeEventListener('open-logs', onOpenLogs);
    };
  }, []);

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setConnecting(true);
    setError('');
    try {
      const result = await invoke<{ warning: string | null }>('login', { req: { email, password, rememberMe } });
      setPassword('');
      setWarning(result.warning ?? '');
      const savedDevices = await loadDevices();
      setLoggedIn(true);
      // Saved devices connect by themselves. Without any, go straight to device discovery
      setShowAddDevice(savedDevices.length === 0);
      if (savedDevices.length === 0) scanNetwork();
    } catch (err) {
      setError(String(err));
    } finally {
      setConnecting(false);
    }
  };

  const handleAddDevice = async (e: React.FormEvent) => {
    e.preventDefault();
    setConnecting(true);
    setError('');
    try {
      await invoke('add_device', { ip: deviceIp });
      setShowAddDevice(false);
      setDeviceIp('');
      await loadDevices();
      setSelectedDevice(deviceIp);
    } catch (err) {
      setError(String(err));
    } finally {
      setConnecting(false);
    }
  };

  /** Needs no account, so it also works from the sign-in screen. */
  const handleUseVirtualStrip = async () => {
    setConnecting(true);
    setError('');
    try {
      await invoke('add_device', { ip: VIRTUAL_STRIP });
      await loadDevices();
      setLoggedIn(true);
      setShowAddDevice(false);
      setSelectedDevice(VIRTUAL_STRIP);
      setView('gallery');
    } catch (err) {
      setError(String(err));
    } finally {
      setConnecting(false);
    }
  };

  const hasVirtualStrip = devices.some(device => device.is_virtual);
  const virtualStripButton = (
    <button type="button" onClick={handleUseVirtualStrip} disabled={connecting}
      className="w-full py-2 text-sm text-zinc-400 hover:text-violet-400 border border-zinc-800 hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50">
      Use a virtual strip
    </button>
  );

  const handleLogout = async () => {
    const result = await invoke<{ warning: string | null }>('logout');
    setWarning(result.warning ?? '');
    setError('');
    setLoggedIn(false);
    setDevices([]);
    setReconnects({});
    setSelectedDevice(null);
    setView('devices');
  };

  const toggleAutoStart = async () => {
    const newValue = !autoStart;
    setAutoStart(newValue);
    try {
      if (newValue) {
        await enable();
      } else {
        await disable();
      }
    } catch (err) {
      console.error('Failed to toggle autostart:', err);
      setAutoStart(!newValue); // revert
    }
  };

  const handleRemoveDevice = async (ip: string) => {
    await invoke('delete_device', { ip });
    await loadDevices();
    if (selectedDevice === ip) {
      setSelectedDevice(devices.find(d => d.ip !== ip)?.ip || null);
    }
    // Without an account, only the virtual strip kept the sign-in screen away
    if (ip === VIRTUAL_STRIP) {
      const { authenticated } = await invoke<{ authenticated: boolean }>('auth_status');
      setLoggedIn(authenticated);
    }
  };

  const handleReconnect = async (ip: string) => {
    const showReconnect = (running: boolean, error: string) =>
      setReconnects(current => ({ ...current, [ip]: { running, error } }));
    showReconnect(true, '');
    try {
      await invoke('reconnect_device', { ip });
      await loadDevices();
      showReconnect(false, '');
    } catch (err) {
      showReconnect(false, String(err));
      loadDevices();
    }
  };

  const scanNetwork = async () => {
    setScanning(true);
    setDiscoveredDevices([]);
    try {
      const data: { potential_devices: { ip: string }[] } = await invoke('discover_devices_cmd');
      const existingIps = devices.map(d => d.ip);
      setDiscoveredDevices(
        data.potential_devices
          .map((d) => d.ip)
          .filter((ip) => !existingIps.includes(ip))
      );
    } catch (err) {
      console.error('Scan failed:', err);
    } finally {
      setScanning(false);
    }
  };

  const currentDevice = devices.find(d => d.ip === selectedDevice);
  // Stays open while the strip is unreachable, as the view recovers by itself
  const openDevice = currentDevice ?? null;

  const showDevices = () => {
    setView('devices');
    loadDevices();
  };

  const togglePower = async () => {
    if (!currentDevice) return;
    const newState = !currentDevice.device_on;
    const powerChanged = await getStripChanges(selectedDevice).sendWholeStripChange('device_power', { on: newState });
    // Reloading an unreachable strip would only wait for it again, so the next read updates the button instead
    if (powerChanged) await loadDevices();
  };

  const handlePowerRead = (ip: string, isOn: boolean) => {
    // Scenes and colors turn the strip on, and an unreachable strip was listed without its power
    setDevices(current => (current.some(device => device.ip === ip && (!device.connected || device.device_on !== isOn))
      ? current.map(device => (device.ip === ip ? { ...device, connected: true, device_on: isOn } : device))
      : current));
  };

  const handleLoginRefused = (ip: string) => {
    setDevices(current => (current.some(device => device.ip === ip && !device.login_refused)
      ? current.map(device => (device.ip === ip ? { ...device, login_refused: true } : device))
      : current));
  };

  const needsReconnect = (device: DeviceInfo) => !device.connected || device.login_refused;

  const reconnectButton = (device: DeviceInfo) => {
    const isRunning = reconnects[device.ip]?.running ?? false;
    return (
      <button onClick={(e) => { e.stopPropagation(); handleReconnect(device.ip); }} disabled={isRunning}
        className="p-1.5 text-zinc-400 hover:text-emerald-400 hover:bg-zinc-800 rounded-lg" title={isRunning ? 'Reconnecting...' : 'Reconnect'}>
        <RefreshCw size={14} className={isRunning ? 'animate-spin' : ''} />
      </button>
    );
  };

  const connectionProblem = (device: DeviceInfo) => needsReconnect(device) && (
    <>
      {device.login_refused && (
        <p role="alert" className="mt-2 text-xs text-amber-400">
          The strip refused the login. The password may have changed, so sign out and sign in again. Reconnect makes one new attempt.
        </p>
      )}
      {reconnects[device.ip]?.error && (
        <p role="alert" className="mt-2 text-xs text-red-400 break-words">{reconnects[device.ip].error} <ViewLogsLink /></p>
      )}
    </>
  );

  if (loading) {
    return (
      <div className="h-screen flex flex-col bg-[#0a0a12]">
        <TitleBar />
        <div className="flex-1 flex items-center justify-center">
          <Loader2 className="animate-spin text-violet-500" size={28} />
        </div>
      </div>
    );
  }

  // Logs screen, reachable from Settings and from any error message.
  if (showLogs) {
    return <LogsScreen onBack={() => setShowLogs(false)} />;
  }

  // Login screen
  if (!loggedIn) {
    return (
      <div className="h-screen flex flex-col bg-[#0a0a12]">
        <TitleBar />
        <div className="flex-1 flex flex-col items-center justify-center p-8">
          <div className="w-14 h-14 rounded-2xl bg-gradient-to-br from-violet-500 to-fuchsia-500 flex items-center justify-center mb-6">
            <Sparkles size={28} className="text-white" />
          </div>
          <h1 className="text-xl font-semibold mb-1">Tapo Controller</h1>
          <p className="text-zinc-500 text-sm mb-6">Sign in with your Tapo account</p>

          <form onSubmit={handleLogin} className="w-full max-w-xs space-y-3">
            <div className="relative">
              <Mail size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500" />
              <input type="email" value={email} onChange={e => setEmail(e.target.value)} placeholder="Tapo Email"
                className="w-full pl-10 pr-3 py-2.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm focus:outline-none focus:border-violet-500 transition-colors" required />
            </div>
            <div className="relative">
              <Lock size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500" />
              <input type="password" value={password} onChange={e => setPassword(e.target.value)} placeholder="Password"
                className="w-full pl-10 pr-3 py-2.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm focus:outline-none focus:border-violet-500 transition-colors" required />
            </div>
            <label className="flex items-center gap-2 cursor-pointer">
              <input type="checkbox" checked={rememberMe} onChange={e => setRememberMe(e.target.checked)}
                className="w-4 h-4 rounded bg-zinc-900 border-zinc-700 text-violet-600 focus:ring-violet-500 focus:ring-offset-0" />
              <span className="text-sm text-zinc-400">Remember me</span>
            </label>
            {warning && <p className="text-amber-400 text-xs">{warning}</p>}
            {error && <p className="text-red-400 text-xs">{error} <ViewLogsLink /></p>}
            <button type="submit" disabled={connecting}
              className="w-full py-2.5 bg-violet-600 hover:bg-violet-500 rounded-lg text-sm font-medium disabled:opacity-50 flex items-center justify-center gap-2 transition-colors">
              {connecting ? <><Loader2 size={16} className="animate-spin" /> Signing in...</> : 'Sign In'}
            </button>
          </form>
          <div className="mt-6 w-full max-w-xs space-y-2 border-t border-zinc-800 pt-6">
            {virtualStripButton}
            <p className="text-center text-xs text-zinc-500">Try the app without a strip or an account.</p>
          </div>
        </div>
      </div>
    );
  }

  // Settings screen
  if (showSettings) {
    return (
      <div className="h-screen flex flex-col bg-[#0a0a12]">
        <TitleBar />
        <div className="flex-1 flex flex-col w-full max-w-lg mx-auto p-4 md:p-6">
          <button onClick={() => setShowSettings(false)} className="flex items-center gap-1 text-zinc-400 hover:text-white mb-4">
            <ChevronLeft size={16} /> Back
          </button>
          <h2 className="text-lg font-semibold mb-4">Settings</h2>

          <div className="space-y-3">
            <div className="flex items-center justify-between p-3 bg-zinc-900/50 rounded-xl">
              <div>
                <p className="text-sm font-medium">Start on login</p>
                <p className="text-xs text-zinc-500">Launch app when Windows starts</p>
              </div>
              <button onClick={toggleAutoStart}
                className={`w-12 h-6 rounded-full transition-colors ${autoStart ? 'bg-violet-600' : 'bg-zinc-700'}`}>
                <div className={`w-5 h-5 rounded-full bg-white shadow transition-transform ${autoStart ? 'translate-x-6' : 'translate-x-0.5'}`} />
              </button>
            </div>

            <button onClick={() => setShowLogs(true)}
              className="w-full flex items-center justify-between p-3 bg-zinc-900/50 rounded-xl text-left hover:bg-zinc-800 transition-colors">
              <div>
                <p className="text-sm font-medium">Logs</p>
                <p className="text-xs text-zinc-500">See what the app has done, and any failures</p>
              </div>
              <ChevronLeft size={16} className="rotate-180 text-zinc-500" />
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Add device screen
  if (showAddDevice) {
    const isFirstDevice = devices.length === 0;
    return (
      <div className="h-screen flex flex-col bg-[#0a0a12]">
        <TitleBar />
        <div className="flex-1 flex flex-col w-full max-w-lg mx-auto p-4 md:p-6">
          {!isFirstDevice && (
            <button onClick={() => { setShowAddDevice(false); setError(''); }} className="flex items-center gap-1 text-zinc-400 hover:text-white mb-4">
              <ChevronLeft size={16} /> Back
            </button>
          )}
          <h2 className="text-lg font-semibold mb-2">{isFirstDevice ? 'Add Your First Device' : 'Add Device'}</h2>
          {isFirstDevice && (
            <p className="text-zinc-500 text-sm mb-4">Scan your network to find Tapo devices</p>
          )}

          <form onSubmit={handleAddDevice} className="space-y-3">
            <div className="relative">
              <Wifi size={16} className="absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500" />
              <input type="text" value={deviceIp} onChange={e => setDeviceIp(e.target.value)} placeholder="Device IP address"
                className="w-full pl-10 pr-10 py-2.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm focus:outline-none focus:border-violet-500 transition-colors" required />
              <button type="button" onClick={scanNetwork} disabled={scanning}
                className="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-zinc-500 hover:text-violet-400 disabled:opacity-50">
                <Search size={16} className={scanning ? 'animate-pulse' : ''} />
              </button>
            </div>

            {scanning && (
              <div className="flex items-center gap-2 text-zinc-400 text-sm">
                <Loader2 size={14} className="animate-spin" />
                Scanning network...
              </div>
            )}

            {discoveredDevices.length > 0 && (
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <p className="text-xs text-zinc-500">Found {discoveredDevices.length} potential device(s):</p>
                  <button type="button" onClick={scanNetwork} disabled={scanning}
                    className="text-xs text-zinc-400 hover:text-violet-400 flex items-center gap-1 disabled:opacity-50">
                    <RefreshCw size={12} className={scanning ? 'animate-spin' : ''} /> Refresh
                  </button>
                </div>
                <div className="flex flex-wrap gap-1">
                  {discoveredDevices.map(ip => (
                    <button key={ip} type="button" onClick={() => setDeviceIp(ip)}
                      className={`px-3 py-1.5 text-xs rounded-lg transition-colors ${deviceIp === ip ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400 hover:bg-zinc-700'}`}>
                      {ip}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {!scanning && discoveredDevices.length === 0 && (
              <button type="button" onClick={scanNetwork}
                className="w-full py-2 text-sm text-zinc-400 hover:text-violet-400 border border-zinc-800 hover:border-zinc-700 rounded-lg transition-colors flex items-center justify-center gap-2">
                <Search size={14} /> Scan Network
              </button>
            )}

            {warning && <p className="text-amber-400 text-xs">{warning}</p>}
            {error && <p className="text-red-400 text-xs">{error} <ViewLogsLink /></p>}
            <button type="submit" disabled={connecting || !deviceIp}
              className="w-full py-2.5 bg-violet-600 hover:bg-violet-500 rounded-lg text-sm font-medium disabled:opacity-50 flex items-center justify-center gap-2">
              {connecting ? <><Loader2 size={16} className="animate-spin" /> Connecting...</> : 'Add Device'}
            </button>
            {!hasVirtualStrip && virtualStripButton}
            {isFirstDevice && (
              <button type="button" onClick={handleLogout} disabled={connecting}
                className="w-full text-xs text-zinc-400 hover:text-violet-400 disabled:opacity-50">
                Wrong email or password? Sign out
              </button>
            )}
          </form>
        </div>
      </div>
    );
  }

  // Device selection
  if (view === 'devices' || !openDevice) {
    return (
      <div className="h-screen flex flex-col bg-[#0a0a12]">
        <TitleBar />
        <div className="flex-1 overflow-auto p-4 md:p-6">
          <div className="max-w-3xl mx-auto space-y-4">
            {/* Device List Header */}
            <div className="flex items-center justify-between">
              <span className="text-sm text-zinc-500 uppercase tracking-wider">Devices ({devices.length})</span>
              <div className="flex items-center gap-1">
                <button onClick={() => { setShowAddDevice(true); setDeviceIp(''); setError(''); setWarning(''); }}
                  className="p-2 text-zinc-400 hover:text-violet-400 hover:bg-zinc-800 rounded-lg transition-colors" title="Add device">
                  <Plus size={16} />
                </button>
                <button onClick={() => setShowSettings(true)}
                  className="relative p-2 text-zinc-400 hover:text-violet-400 hover:bg-zinc-800 rounded-lg transition-colors" title="Settings">
                  <Settings size={16} />
                  {hasUnreadErrors && (
                    <span className="absolute top-1 right-1 w-2 h-2 rounded-full bg-violet-500" aria-label="New errors in the logs" />
                  )}
                </button>
                <button onClick={handleLogout}
                  className="p-2 text-zinc-400 hover:text-red-400 hover:bg-zinc-800 rounded-lg transition-colors" title="Logout">
                  <LogOut size={16} />
                </button>
              </div>
            </div>

            {warning && <p className="text-amber-400 text-xs">{warning}</p>}

            {/* Device Cards */}
            <div className="space-y-3">
              {devices.map(device => (
                <div key={device.ip}
                  onClick={() => { if (device.connected) { setSelectedDevice(device.ip); setView('gallery'); } }}
                  className={`p-4 rounded-xl border transition-all cursor-pointer ${
                    device.connected
                      ? 'bg-zinc-900/50 border-zinc-800 hover:border-violet-500'
                      : 'bg-zinc-900/30 border-zinc-800/50 opacity-60'
                  }`}>
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <div className={`w-2 h-2 rounded-full ${device.connected ? (device.device_on ? 'bg-emerald-400' : 'bg-zinc-500') : 'bg-red-400'}`} />
                      <div>
                        <div className="flex items-center gap-2 text-base font-medium">
                          {device.nickname || 'LED Device'} {device.is_virtual && <VirtualLabel />}
                        </div>
                        <div className="text-xs text-zinc-500">{device.is_virtual ? 'Only in this app, for trying things out' : device.ip}</div>
                      </div>
                    </div>
                    <div className="flex items-center gap-1">
                      {needsReconnect(device) && reconnectButton(device)}
                      <button onClick={(e) => { e.stopPropagation(); handleRemoveDevice(device.ip); }}
                        className="p-1.5 text-zinc-400 hover:text-red-400 hover:bg-zinc-800 rounded-lg" title="Remove">
                        <Trash2 size={14} />
                      </button>
                    </div>
                  </div>
                  {device.connected && device.brightness !== null && (
                    <div className="mt-3 flex items-center gap-2">
                      <div className="flex-1 h-1 bg-zinc-800 rounded-full overflow-hidden">
                        <div className="h-full bg-amber-400 transition-all" style={{ width: `${device.brightness}%` }} />
                      </div>
                      <span className="text-xs text-zinc-500">{device.brightness}%</span>
                    </div>
                  )}
                  {connectionProblem(device)}
                </div>
              ))}
            </div>

            {devices.length === 0 && (
              <div className="text-center py-8">
                <p className="text-zinc-500 text-sm">No devices yet</p>
                <button onClick={() => setShowAddDevice(true)}
                  className="mt-2 px-4 py-2 bg-violet-600 hover:bg-violet-500 rounded-lg text-sm font-medium transition-colors">
                  Add Device
                </button>
              </div>
            )}

            {!hasVirtualStrip && (
              <div className="space-y-2">
                {virtualStripButton}
                <p className="text-center text-xs text-zinc-500">Try things out without touching a real strip.</p>
                {error && <p role="alert" className="text-center text-red-400 text-xs">{error} <ViewLogsLink /></p>}
              </div>
            )}
          </div>
        </div>
      </div>
    );
  }

  return (
    <DeviceView key={openDevice.ip} ip={openDevice.ip} nickname={openDevice.nickname} isVirtual={openDevice.is_virtual} isOn={openDevice.device_on ?? false}
      initialBrightness={openDevice.brightness ?? 100} tab={view} studioTool={studioTool} colorChoices={colorChoices}
      connectionProblem={connectionProblem(openDevice)} reconnectButton={openDevice.login_refused && reconnectButton(openDevice)}
      onOpenTab={setView} onOpenTool={tool => { setStudioTool(tool); setView('studio'); }}
      onShowDevices={showDevices} onPower={togglePower}
      onPowerRead={isOn => handlePowerRead(openDevice.ip, isOn)} onLoginRefused={() => handleLoginRefused(openDevice.ip)} />
  );
}

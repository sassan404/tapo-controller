import React from 'react';
import ReactDOM from 'react-dom/client';
import { error } from '@tauri-apps/plugin-log';
import { getCurrentWindow } from '@tauri-apps/api/window';
import App from './App';
import { VirtualStripWindow } from './components/VirtualStripWindow';
import { VIRTUAL_STRIP } from './virtualStrip';
import './styles/index.css';

// Unexpected JavaScript errors and rejected promises go to the log history.
window.addEventListener('error', (event) => {
  error(`Unexpected error: ${event.message} at ${event.filename}:${event.lineno}:${event.colno}`).catch(() => {});
});

window.addEventListener('unhandledrejection', (event) => {
  const reason = event.reason;
  const detail = reason instanceof Error ? `${reason.message}\n${reason.stack ?? ''}` : String(reason);
  error(`Unhandled rejection: ${detail}`).catch(() => {});
});

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    {getCurrentWindow().label === VIRTUAL_STRIP ? <VirtualStripWindow /> : <App />}
  </React.StrictMode>
);

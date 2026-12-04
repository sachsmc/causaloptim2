import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { applyTheme } from './theme/store';
import { useTheme } from './theme/store';
import './index.css';

applyTheme(useTheme.getState().choice);
// Follow the OS setting while the choice is "system".
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
  applyTheme(useTheme.getState().choice);
});

const root = document.getElementById('root');
if (!root) throw new Error('missing #root');
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

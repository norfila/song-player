import React from 'react';
import ReactDOM from 'react-dom/client';
import './i18n';
import App from './App';
import './styles.css';
import './linux.css';
import { isLinux } from './lib/platform';
import { readKeyboard } from './lib/shortcuts';

if (isLinux) document.documentElement.dataset.system = 'linux';

// The names of the keys are wanted from the first view on, but nothing waits long for them.
const waitedEnough = new Promise(resolve => setTimeout(resolve, 500));
void Promise.race([readKeyboard(), waitedEnough]).then(() => ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode><App /></React.StrictMode>,
));

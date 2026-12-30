// Between the page and the extension. Only a number passes, and only this way.
(() => {
  if (globalThis.smoothOpaline) return;
  globalThis.smoothOpaline = true;
  const pass = level => typeof level === 'number' && document.dispatchEvent(new CustomEvent('smooth-opaline-sound', { detail: level }));
  const ask = () => chrome.runtime.sendMessage('level').then(level => level !== 1 && pass(level)).catch(() => {});
  chrome.runtime.onMessage.addListener(m => void pass(m?.level));
  // A page that was kept while another one was there heard nothing.
  window.addEventListener('pageshow', e => e.persisted && chrome.runtime.sendMessage('level').then(pass).catch(() => {}));
  ask();
})();

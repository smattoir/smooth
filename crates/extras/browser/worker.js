// One volume for each window. Smooth names a window by its title; no title and no address ever leaves the browser.
const HOST = 'com.smooth_opaline.browser';
const mine = navigator.brave ? 'brave' : (/ (Edg|OPR|Vivaldi)\//.exec(navigator.userAgent)?.[1] ?? 'chrome');
const EXES = { brave: 'brave.exe', Edg: 'msedge.exe', OPR: 'opera.exe', Vivaldi: 'vivaldi.exe' };
let port = null, tried = 0;

const levels = async () => (await chrome.storage.session.get('levels')).levels ?? {};
const levelOf = async window => (await levels())[window] ?? 100;

// Which window has this title: the page in front, and after it what the browser adds.
export function find(windows, title) {
  const long = w => {
    const t = w.tabs?.find(t => t.active)?.title;
    return !t ? 0 : title === t || title.startsWith(t + ' ') || title.endsWith(' - ' + t) ? t.length : 0;
  };
  const most = Math.max(0, ...windows.map(long));
  let found = most ? windows.filter(w => long(w) === most) : [];
  // Twice the same page: the one that is heard.
  const loud = found.filter(w => w.tabs.some(t => t.audible));
  if (found.length > 1 && loud.length) found = loud;
  return found.map(w => w.id);
}
// Several of these browsers do not say that they are one of a kind.
export const isMine = (exe, me = mine) => me === 'chrome' ? !Object.values(EXES).includes(exe) : EXES[me] === exe;

function show(window, level) {
  chrome.tabs.query({ windowId: window }).then(tabs => tabs.forEach(t => tell(t.id, level)));
}
function tell(tab, level) {
  chrome.tabs.sendMessage(tab, { level: level / 100 }).catch(() => {});
  const low = level < 100;
  chrome.action.setBadgeText({ tabId: tab, text: low ? String(level) : '' }).catch(() => {});
  chrome.action.setTitle({ tabId: tab, title: low ? chrome.i18n.getMessage('level', String(level)) : 'Smooth Opaline' }).catch(() => {});
}
async function set(window, level) {
  const all = await levels();
  if (level === 100) delete all[window];
  else all[window] = level;
  await chrome.storage.session.set({ levels: all });
  show(window, level);
}
async function turn(m) {
  if (!isMine(m.browser)) return {};
  const found = find(await chrome.windows.getAll({ populate: true }), m.title);
  let level;
  for (const w of found) {
    const now = Math.min(100, Math.max(0, await levelOf(w) + m.steps));
    await set(w, now);
    level = Math.max(level ?? 0, now);
  }
  return { hit: found.length, level };
}
// Smooth has put newer files into the folder.
async function renew(version) {
  if (!version || version === chrome.runtime.getManifest().version) return;
  // Once: where the files stayed old, loading them again and again helps nobody.
  if ((await chrome.storage.local.get('tried')).tried === version) return;
  await chrome.storage.local.set({ tried: version });
  chrome.runtime.reload();
}

function join() {
  // While Smooth is not there, every try starts its program for nothing.
  if (port || Date.now() - tried < 20000) return;
  tried = Date.now();
  const p = port = chrome.runtime.connectNative(HOST);
  // One after the other, so that no notch is lost.
  let last = Promise.resolve();
  p.onMessage.addListener(m => {
    last = last.then(async () => {
      p.postMessage({ n: m.n, ...await turn(m).catch(() => ({})) });
      await renew(m.version);
    }).catch(() => {});
  });
  p.onDisconnect.addListener(() => {
    void chrome.runtime.lastError;
    if (port === p) port = null;
  });
}

chrome.runtime.onMessage.addListener((m, from, answer) => {
  if (m !== 'level' || !from.tab) return;
  levelOf(from.tab.windowId).then(level => {
    answer(level / 100);
    if (level < 100 && !from.frameId) tell(from.tab.id, level);
  });
  return true;
});
chrome.tabs.onAttached.addListener(async (tab, to) => tell(tab, await levelOf(to.newWindowId)));
chrome.windows.onRemoved.addListener(async w => {
  const all = await levels();
  delete all[w];
  await chrome.storage.session.set({ levels: all });
});
chrome.action.onClicked.addListener(tab => set(tab.windowId, 100));
chrome.windows.onFocusChanged.addListener(join);
chrome.alarms.onAlarm.addListener(join);
chrome.alarms.create('join', { periodInMinutes: 1 });
chrome.runtime.onStartup.addListener(join);
chrome.runtime.onInstalled.addListener(async () => {
  // Pages that were open already.
  for (const t of await chrome.tabs.query({ url: ['http://*/*', 'https://*/*'] })) {
    const target = { tabId: t.id, allFrames: true };
    chrome.scripting.executeScript({ target, files: ['page.js'], world: 'MAIN' })
      .then(() => chrome.scripting.executeScript({ target, files: ['frame.js'] })).catch(() => {});
  }
});
join();

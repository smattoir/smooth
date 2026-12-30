// Tries the extension in a browser of its own, with the real program between them: node .github/fork/browser.mjs <browser.exe> <smooth.exe>
// Smooth itself is played by this script, so it must not run with the extension switched on at the same time.
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import net from 'node:net';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import assert from 'node:assert/strict';

const [browser, smooth] = process.argv.slice(2);
const HOST = 'com.smooth_opaline.browser', ID = 'igpdjebmpknjhippofknmifdamdhjgnb';
const KEY = `HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\${HOST}`;
const wait = ms => new Promise(r => setTimeout(r, ms));
const reg = (...a) => execFileSync('reg', a, { stdio: 'ignore' });
try { reg('query', KEY); console.log('The extension is set up on this computer, so this is not tried.'); process.exit(2); } catch {}

const page = name => `<title>${name}</title><audio id=a loop src=/s.wav></audio><audio id=b loop src=/s.wav></audio><script>
const make = AudioContext.prototype.createGain, gains = window.gains = [];
AudioContext.prototype.createGain = function () { const g = make.call(this); gains.push(g); return g; };
window.go = async () => {
  a.volume = 0.8; await a.play();
  const c = window.c = new AudioContext(); await c.resume();
  const o = c.createOscillator(); o.connect(c.destination); o.start();
  b.volume = 0.5; c.createMediaElementSource(b).connect(c.destination); await b.play();
  window.loose = new Audio('/s.wav'); loose.loop = true; await loose.play();
};</script>`;
const wav = Buffer.alloc(44 + 16000); wav.write('RIFF'); wav.writeUInt32LE(36 + 16000, 4); wav.write('WAVEfmt ', 8);
wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22); wav.writeUInt32LE(8000, 24); wav.writeUInt32LE(16000, 28);
wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(16000, 40);
for (let i = 0; i < 8000; i++) wav.writeInt16LE(Math.sin(i / 3) * 9000, 44 + i * 2);
const web = createServer((q, r) => {
  const sound = q.url === '/s.wav';
  r.setHeader('content-type', sound ? 'audio/wav' : 'text/html');
  r.end(sound ? wav : page(q.url.slice(1)));
}).listen(0, '127.0.0.1');
await new Promise(r => web.on('listening', r));
const at = `http://127.0.0.1:${web.address().port}`;

const session = execFileSync('powershell', ['-NoProfile', '-Command', '(Get-Process -Id $PID).SessionId']).toString().trim();
let link, answers = [], rest = '';
const pipe = net.createServer(s => {
  link = s;
  s.on('error', () => {});
  s.on('data', d => { rest += d; for (let i; (i = rest.indexOf('\n')) >= 0; rest = rest.slice(i + 1)) answers.shift()?.(JSON.parse(rest.slice(0, i))); });
}).listen(`\\\\.\\pipe\\SmoothOpaline.Browser.${session}`);
let n = 0;
const turn = (title, steps, exe) => new Promise(r => { answers.push(r); link.write(JSON.stringify({ n: ++n, browser: exe, title, steps, version: '' }) + '\n'); });

const dir = mkdtempSync(join(tmpdir(), 'smooth-ext-'));
writeFileSync(join(dir, 'host.json'), JSON.stringify({ name: HOST, description: 'test', path: resolve(smooth), type: 'stdio', allowed_origins: [`chrome-extension://${ID}/`] }));
reg('add', KEY, '/ve', '/d', join(dir, 'host.json'), '/f');
const run = spawn(browser, ['--headless=new', '--remote-debugging-pipe', '--enable-unsafe-extension-debugging', `--user-data-dir=${join(dir, 'p')}`, '--mute-audio', '--no-first-run',
  '--autoplay-policy=no-user-gesture-required', 'about:blank'], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
let id = 0, buf = '';
const open = new Map();
run.stdio[4].on('data', d => { buf += d; for (let i; (i = buf.indexOf('\0')) >= 0; buf = buf.slice(i + 1)) { const m = JSON.parse(buf.slice(0, i)); const o = open.get(m.id); if (o) { open.delete(m.id); m.error ? o[1](new Error(m.error.message)) : o[0](m.result); } } });
const cdp = (method, params = {}, sessionId) => new Promise((a, b) => { open.set(++id, [a, b]); run.stdio[3].write(JSON.stringify({ id, method, params, sessionId }) + '\0'); });
const stop = setTimeout(() => { console.error('too slow'); process.exitCode = 1; run.kill(); }, 60000);
try {
  const got = await cdp('Extensions.loadUnpacked', { path: resolve('crates/extras/browser') });
  assert.equal(got.id, ID);
  async function show(name) {
    const { targetId } = await cdp('Target.createTarget', { url: `${at}/${name}`, newWindow: true });
    const { sessionId } = await cdp('Target.attachToTarget', { targetId, flatten: true });
    await wait(700);
    const { frameTree } = await cdp('Page.getFrameTree', {}, sessionId);
    const { executionContextId: contextId } = await cdp('Page.createIsolatedWorld', { frameId: frameTree.frame.id }, sessionId);
    const say = async (expression, more = {}) => {
      const r = await cdp('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, ...more }, sessionId);
      assert(!r.exceptionDetails, JSON.stringify(r.exceptionDetails));
      return r.result.value;
    };
    return { say, real: async () => (await say('[a.volume, b.volume]', { contextId })).map(v => +v.toFixed(3)), gain: async () => +(await say('gains[0].gain.value')).toFixed(2) };
  }
  const one = await show('One'), two = await show('Two');
  for (const p of [one, two]) await p.say('go()');
  for (let i = 0; !link && i < 100; i++) await wait(100);
  assert(link, 'the browser did not start the program');
  const name = await one.say("navigator.brave ? 'Brave' : navigator.userAgent.includes(' Edg/') ? 'Microsoft Edge' : 'Chromium'");
  const exe = { Brave: 'brave.exe', 'Microsoft Edge': 'msedge.exe', Chromium: 'chrome.exe' }[name];

  assert.deepEqual(await turn(`One - ${name}`, -40, exe), { n: 1, hit: 1, level: 60 });
  await wait(200);
  assert.deepEqual(await one.real(), [0.48, 0.5], 'the second one goes through Web Audio');
  assert.equal(await one.gain(), 0.6);
  assert.deepEqual(await one.say('[a.volume, b.volume, loose.volume]'), [0.8, 0.5, 1], 'the page sees what it chose');
  assert.deepEqual([await two.real(), await two.gain()], [[0.8, 0.5], 1], 'the other window stays');
  await one.say('a.volume = 0.5');
  assert.deepEqual(await one.real(), [0.3, 0.5]);
  assert.equal(await one.say('try { a.volume = 2; "no" } catch (e) { e.name }'), 'IndexSizeError');

  await one.say('location.reload()'); await wait(1000); await one.say('go()'); await wait(200);
  assert.equal(await one.say('+gains[0].gain.value.toFixed(2)'), 0.6, 'a new page in the window is as loud');

  assert.equal((await turn(`One - ${name}`, 100, exe)).level, 100);
  assert.equal((await turn(`Three - ${name}`, -4, exe)).hit, 0);
  assert.equal((await turn(`One - ${name}`, -4, name === 'Brave' ? 'msedge.exe' : 'brave.exe')).hit, undefined, 'that is another browser');
  await wait(200);
  assert.equal(await one.gain(), 1);
  // Many notches at once: none is lost.
  const many = await Promise.all(Array.from({ length: 10 }, () => turn(`Two - ${name}`, -2, exe)));
  assert.equal(many.at(-1).level, 80);
  const begin = performance.now(); await turn(`Two - ${name}`, 0, exe);
  console.log(`ok, an answer takes ${Math.round(performance.now() - begin)} ms`);
} catch (e) { console.error(e); process.exitCode = 1; } finally {
  clearTimeout(stop);
  reg('delete', KEY, '/f');
  await cdp('Browser.close').catch(() => {}); link?.destroy(); pipe.close(); web.close(); web.closeAllConnections();
  await wait(1500); run.kill();
  try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch (e) { console.log('left behind:', dir); }
  process.exit();
}

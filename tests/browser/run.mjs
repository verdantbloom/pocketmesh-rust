// Drives the built app (dist/) in headless Chrome and Firefox. Needs only Node 22 or newer and the browsers.
//
//   node tests/browser/run.mjs [chrome] [firefox]      default: both
//
// POCKETCAD_MESH_FIXTURES  the shared fixtures/mesh folder, default ../fixtures/mesh
// GLTF_VALIDATOR           the folder of the npm package gltf-validator, to check the GLB files
// CHROME, GECKODRIVER      commands to use, default google-chrome and geckodriver
// SHOTS                    a folder for screenshots, default none

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

import { testFeedback } from './feedback.mjs';

const ROOT = fileURLToPath(new URL('../..', import.meta.url));
const FIXTURES = resolve(process.env.POCKETCAD_MESH_FIXTURES ?? join(ROOT, '../fixtures/mesh'));
/** Page script: the bindings exist before the module behind them is ready, and fail until then. */
const READY = `(() => { try { window.wasmBindings.test_snapshot(); return true; } catch { return false; } })()`;
/** Modifier keys as Chrome counts them. */
const [CTRL, SHIFT] = [2, 8];
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** Calls `read` until it gives something, or fails after `seconds`. */
async function until(what, read, seconds = 20) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const value = await read();
    if (value) return value;
    if (Date.now() > end) throw new Error(`Waited ${seconds} s for: ${what}`);
    await sleep(25);
  }
}

const fixtures = readdirSync(FIXTURES, { recursive: true, encoding: 'utf8' })
  .filter((f) => f.endsWith('.pmesh'))
  .sort()
  .map((file) => {
    const path = join(FIXTURES, file);
    const expected = readFileSync(path.replace(/\.pmesh$/, '.expected.json'), 'utf8');
    return { name: file.slice(0, -6), path, pmesh: readFileSync(path, 'utf8'), expected };
  });
const fixture = (name) => fixtures.find((f) => f.name === name);

/** The policy of the live site. */
const POLICY = [
  "default-src 'self'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "worker-src 'self' blob:",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "connect-src 'self'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join('; ');

/** Stands in for the feedback service: what it was sent, and what it answers. */
const service = { reports: [], status: 200 };
const FEEDBACK = {
  app: 'pocketmesh-rust',
  title: 'pocketmesh',
  nameField: 'name',
  triangles: 12,
  count: 'objects',
};
/** A document whose name must not get out. */
const PRIVATE = JSON.stringify({ ...JSON.parse(fixture('cube').pmesh), name: 'Secret plans' });

/** Serves dist/ from a subfolder only, to prove that it does not depend on where it is. */
function serve() {
  const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css' };
  const server = createServer((request, response) => {
    const path = new URL(request.url, 'http://x').pathname;
    if (request.method === 'POST' && path === '/api/feedback') {
      const parts = [];
      request.on('data', (part) => parts.push(part));
      request.on('end', () => {
        service.reports.push(JSON.parse(Buffer.concat(parts).toString()));
        response.writeHead(service.status, { 'content-type': 'application/json' });
        response.end(JSON.stringify({ ok: service.status === 200 }));
      });
      return;
    }
    const file = path.startsWith('/some/folder/') ? path.slice('/some/folder/'.length) || 'index.html' : '';
    const full = join(ROOT, 'dist', file);
    if (!file || file.includes('..') || !existsSync(full)) {
      response.writeHead(404).end();
      return;
    }
    const type = types[extname(full)] ?? 'application/octet-stream';
    response.writeHead(200, { 'content-type': type, 'content-security-policy': POLICY });
    response.end(readFileSync(full));
  });
  return new Promise((done) => {
    server.listen(0, '127.0.0.1', () => {
      done({ server, url: `http://127.0.0.1:${server.address().port}/some/folder/` });
    });
  });
}

function near(got, want, what, relative = 1e-6) {
  assert.ok(Math.abs(got - want) <= relative * Math.abs(want), `${what}: ${got}, expected ${want}`);
}

/** Runs in the page: every fixture through the core compiled to WebAssembly. */
const CHECK_FIXTURES = `(list) => list.map((f) => {
  const start = performance.now();
  const line = window.wasmBindings.check_fixture(f.pmesh, f.expected);
  return { name: f.name, line, ms: performance.now() - start };
})`;

function reportFixtures(browser, results) {
  const failed = results.filter((r) => !r.line.startsWith('pass'));
  for (const r of failed) console.log(`  ${r.name}: ${r.line}`);
  const slowest = results.reduce((a, b) => (a.ms > b.ms ? a : b));
  const passed = results.length - failed.length;
  console.log(
    `${browser}: ${passed} of ${results.length} fixtures passed in WebAssembly, slowest ${slowest.name} ${slowest.ms.toFixed(1)} ms`,
  );
  assert.ok(results.length > 0 && failed.length === 0);
}

// ---------------------------------------------------------------------------------------------- Chrome

class Chrome {
  #next = 1;
  #waiting = new Map();
  complaints = [];
  chooser = undefined;

  static async start(folder) {
    const chrome = new Chrome();
    chrome.downloads = mkdtempSync(join(folder, 'downloads-'));
    const profile = mkdtempSync(join(folder, 'chrome-'));
    const command = process.env.CHROME ?? 'google-chrome';
    chrome.process = spawn(
      command,
      [
        '--headless=new',
        '--remote-debugging-port=0',
        `--user-data-dir=${profile}`,
        '--no-first-run',
        '--no-default-browser-check',
        '--use-angle=swiftshader',
        '--enable-unsafe-swiftshader',
        '--window-size=1280,800',
        'about:blank',
      ],
      { stdio: 'ignore' },
    );
    const portFile = join(profile, 'DevToolsActivePort');
    const port = await until('Chrome', () => existsSync(portFile) && readFileSync(portFile, 'utf8').split('\n')[0]);
    const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    chrome.socket = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
    chrome.socket.addEventListener('message', (m) => chrome.#receive(JSON.parse(m.data)));
    await new Promise((done) => chrome.socket.addEventListener('open', done));
    for (const domain of ['Page', 'Runtime', 'Log', 'DOM']) await chrome.send(`${domain}.enable`);
    await chrome.send('Page.setInterceptFileChooserDialog', { enabled: true });
    await chrome.send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: chrome.downloads });
    return chrome;
  }

  #receive(m) {
    if (m.id) {
      const { done, fail } = this.#waiting.get(m.id);
      this.#waiting.delete(m.id);
      if (m.error) fail(new Error(m.error.message));
      else done(m.result);
    } else if (m.method === 'Runtime.exceptionThrown') {
      this.complaints.push(JSON.stringify(m.params.exceptionDetails));
    } else if (m.method === 'Runtime.consoleAPICalled' && ['error', 'warning', 'assert'].includes(m.params.type)) {
      this.complaints.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
    } else if (m.method === 'Log.entryAdded' && ['error', 'warning'].includes(m.params.entry.level)) {
      this.complaints.push(m.params.entry.text);
    } else if (m.method === 'Page.fileChooserOpened') {
      this.chooser = m.params.backendNodeId;
    } else if (m.method === 'Page.javascriptDialogOpening') {
      void this.send('Page.handleJavaScriptDialog', { accept: true });
    }
  }

  send(method, params = {}) {
    const id = this.#next++;
    return new Promise((done, fail) => {
      this.#waiting.set(id, { done, fail });
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }

  async run(expression) {
    const r = await this.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails));
    return r.result.value;
  }

  goto(url) {
    return this.send('Page.navigate', { url });
  }

  async state() {
    const text = await this.run(`${READY} ? window.wasmBindings.test_snapshot() : ''`);
    return text ? JSON.parse(text) : undefined;
  }

  /** Waits until the state of the app passes `test`. */
  async when(what, test) {
    let last;
    try {
      return await until(what, async () => {
        last = await this.state();
        return last && test(last) ? last : undefined;
      });
    } catch (e) {
      throw new Error(`${e.message}\nstate: ${JSON.stringify(last)}\nconsole: ${this.complaints.join('\n')}`);
    }
  }

  async place(name) {
    // New dialogs and menus move in their first frames, so wait until it stays put.
    let before = '';
    const [x, y, w, h] = await until(`${name} on the screen`, async () => {
      const now = (await this.state())?.places[name];
      const still = now && String(now) === before;
      before = String(now);
      if (!still) await sleep(60);
      return still && now;
    });
    return { x: x + w / 2, y: y + h / 2 };
  }

  mouse(type, at, more = {}) {
    return this.send('Input.dispatchMouseEvent', { type, ...at, ...more });
  }

  async clickAt(at) {
    await this.mouse('mouseMoved', at);
    await this.mouse('mousePressed', at, { button: 'left', buttons: 1, clickCount: 1 });
    await this.mouse('mouseReleased', at, { button: 'left', clickCount: 1 });
    await sleep(80);
  }

  async click(name) {
    await this.clickAt(await this.place(name));
  }

  async drag(button, dx, dy, modifiers = 0) {
    const from = await this.place('viewport');
    const buttons = { left: 1, right: 2, middle: 4 }[button];
    await this.mouse('mouseMoved', from, { modifiers });
    await this.mouse('mousePressed', from, { button, buttons, clickCount: 1, modifiers });
    for (let i = 1; i <= 5; i++) {
      const at = { x: from.x + (dx * i) / 5, y: from.y + (dy * i) / 5 };
      await this.mouse('mouseMoved', at, { button, buttons, modifiers });
      await sleep(20);
    }
    await this.mouse('mouseReleased', { x: from.x + dx, y: from.y + dy }, { button, clickCount: 1, modifiers });
    await sleep(80);
  }

  async key(key, code, text, modifiers = 0) {
    const event = { key, windowsVirtualKeyCode: code, modifiers };
    await this.send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', ...event, text });
    await this.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await sleep(50);
  }

  /** Presses the keys for letters and digits, one after another. */
  async type(text) {
    for (const c of text) await this.key(c, c.toUpperCase().charCodeAt(0), c);
  }

  /** Opens a file through the app's own button and the browser's file picker. */
  async open(path) {
    this.chooser = undefined;
    await this.click('Open');
    const backendNodeId = await until('the file picker', () => this.chooser);
    await this.send('DOM.setFileInputFiles', { files: [path], backendNodeId });
  }

  async downloaded(name) {
    const path = join(this.downloads, name);
    await until(`download of ${name}`, () => existsSync(path));
    const bytes = readFileSync(path);
    rmSync(path);
    return bytes;
  }

  async shot(name) {
    if (!process.env.SHOTS) return;
    await sleep(250);
    const { data } = await this.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(join(process.env.SHOTS, `${name}.png`), Buffer.from(data, 'base64'));
  }

  noComplaints() {
    assert.deepEqual(this.complaints, [], 'messages in the browser console');
  }

  async stop() {
    const gone = new Promise((done) => this.process.on('exit', done));
    this.process.kill();
    await gone;
  }
}

const same = (a, b) => assert.deepEqual(JSON.parse(a), JSON.parse(b));
const sameDocument = (state, f) => isDeepStrictEqual(JSON.parse(state.document), JSON.parse(f.pmesh));
const positions = (state) => JSON.parse(state.document).meshes[0].positions;
const position = (state, v) => positions(state).slice(3 * v, 3 * v + 3);

/** Checks a GLB with the validator of the Khronos Group, if there is one. */
async function validate(bytes, what) {
  assert.equal(bytes.toString('latin1', 0, 4), 'glTF');
  let validator;
  try {
    const path = process.env.GLTF_VALIDATOR;
    validator = createRequire(import.meta.url)(path ? resolve(path) : 'gltf-validator');
  } catch {
    console.log(`Chrome: ${what} was not validated: set GLTF_VALIDATOR to a folder with the package gltf-validator`);
    return;
  }
  const { issues, info } = await validator.validateBytes(new Uint8Array(bytes));
  const count = `${issues.numErrors} errors, ${issues.numWarnings} warnings, ${issues.numInfos} infos`;
  console.log(`Chrome: ${what}, glTF validator: ${count}, ${info.totalTriangleCount} triangles`);
  assert.equal(issues.numErrors + issues.numWarnings, 0, JSON.stringify(issues.messages));
  return info;
}

/** The feedback form, on a page of its own. */
async function testFeedbackInChrome(c, url, folder) {
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.document);
  writeFileSync(join(folder, 'private-file.pmesh'), PRIVATE);
  await c.open(join(folder, 'private-file.pmesh'));
  await c.when('the private document', (s) => s.document.includes('Secret plans') && s.measures);
  c.noComplaints();
  const press = async (key, ctrl = false) => {
    const event = { key, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0), modifiers: ctrl ? 2 : 0 };
    await c.send('Input.dispatchKeyEvent', { type: ctrl ? 'rawKeyDown' : 'keyDown', ...event, text: ctrl ? undefined : key });
    await c.send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
    await sleep(30);
  };
  const browser = {
    run: (expression) => c.run(expression),
    click: (name) => c.click(name),
    state: () => c.state(),
    screenshot: async () => (await c.send('Page.captureScreenshot', { format: 'png' })).data,
    downloads: c.downloads,
    press,
  };
  await testFeedback('Chrome', browser, service, FEEDBACK);
  // Chrome itself reports the two answers that were meant to fail, and calls reading the canvas slow.
  c.complaints = c.complaints.filter((text) => !/status of (404|503)|GPU stall due to ReadPixels/.test(text));
  c.noComplaints();

  // On a phone the button and the form fit, with the notice and Send in sight.
  await c.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: false });
  await c.when('the narrow layout', (s) => s.places.viewport[2] === 390);
  const [x, , w] = (await c.state()).places.Feedback;
  assert.ok(x >= 0 && x + w <= 390, 'the Feedback button is outside the window');
  await c.click('Feedback');
  const inside = `[...document.querySelectorAll('.fbi-notice, .fbi-go button')].map((e) => e.getBoundingClientRect())
    .every((r) => r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth)`;
  await until('the form', () => c.run(`document.querySelector('.fbi-check img') && ${inside}`));
  if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, `${FEEDBACK.app}-form-phone-Chrome.png`), Buffer.from(await browser.screenshot(), 'base64'));
  await c.send('Emulation.clearDeviceMetricsOverride');

  // Without the files of the form the app works and says what is missing.
  await c.send('Network.enable');
  await c.send('Network.setBlockedURLs', { urls: ['*/feedback/*'] });
  await c.goto(`${url}?test`);
  await c.when('a new document', (s) => s.document && !s.document.includes('Secret plans'));
  await c.click('Feedback');
  await c.when('the explanation', (s) => s.dialog?.title === 'The feedback form did not load');
  await c.send('Network.setBlockedURLs', { urls: [] });
  c.complaints = c.complaints.filter((text) => !text.includes('ERR_BLOCKED_BY_CLIENT'));
  c.noComplaints();
}

async function testChrome(url, folder) {
  const c = await Chrome.start(folder);
  try {
    await c.goto(`${url}?selftest=1`);
    const result = await until('the self-test', () => c.run('document.body?.dataset.selftest'));
    console.log(`Chrome: self-test ${result}`);
    assert.deepEqual(JSON.parse(result), { ok: true });
    // The self-test reads a pixel back, which Chrome calls slow. Nothing else may be there.
    c.complaints = c.complaints.filter((text) => !text.includes('GPU stall due to ReadPixels'));
    reportFixtures('Chrome', await c.run(`(${CHECK_FIXTURES})(${JSON.stringify(fixtures)})`));

    await c.goto(`${url}?test`);
    const first = await c.when('the first frame', (s) => s.measures?.volume === 8000);
    assert.equal(first.dialog, null);
    console.log(`Chrome: first frame after ${(await c.run('performance.now()')).toFixed(0)} ms at most`);
    c.noComplaints();
    await c.shot('object-mode');

    // Every fixture through the file picker: the document as it is, or a message in words.
    for (const f of fixtures) {
      await c.open(f.path);
      if (JSON.parse(f.expected).error) {
        const s = await c.when(f.name, (s) => s.dialog);
        assert.match(s.dialog.title, /was not opened$/);
        assert.match(s.dialog.lines.join(), /^(Mesh|Object) "\w+": .+\.$|newer than this app/, f.name);
        if (f.name.endsWith('wrong-length')) await c.shot('refused-file');
        await c.click('Close');
        await c.when('the message to close', (s) => s.dialog === null);
      } else {
        const s = await c.when(f.name, (s) => s.dialog === null && sameDocument(s, f));
        assert.equal(s.issues.length, f.name === 'unknown-modifier' ? 1 : 0, f.name);
      }
    }
    console.log(`Chrome: ${fixtures.length} fixtures opened through the file picker`);
    c.noComplaints();

    // Select a vertex, move it by typing and by the pointer, undo, redo.
    await c.goto(`${url}?test`);
    await c.when('a new document', (s) => s.measures?.volume === 8000);
    await c.key('Tab', 9);
    await c.when('Edit Mode', (s) => s.editing);
    const v = 6;
    assert.deepEqual(position(await c.state(), v), [10, 10, 10]);
    await c.click(`vertex:${v}`);
    let s = await c.when('one vertex selected', (s) => s.selection.verts.length === 1);
    assert.deepEqual(s.selection.verts, [v]);
    await c.type('gz5');
    s = await c.when('the grab along Z', (s) => s.distance?.[2] === 5);
    assert.equal(s.grab, 'Grab along Z');
    await c.shot('grab');
    await c.key('Enter', 13);
    s = await c.when('the grab to end', (s) => s.grab === null);
    assert.deepEqual(position(s, v), [10, 10, 15]);
    await c.key('z', 90, undefined, CTRL);
    s = await c.when('undo', (s) => position(s, v)[2] === 10);
    assert.equal(s.unsaved, false);
    same(s.document, first.document);
    await c.key('z', 90, undefined, CTRL | SHIFT);
    s = await c.when('redo', (s) => position(s, v)[2] === 15);
    console.log(`Chrome: vertex ${v}: 10, 10, 10; G Z 5 Enter: ${position(s, v)}; undo and redo passed`);

    const from = await c.place(`vertex:${v}`);
    await c.mouse('mouseMoved', from);
    await c.type('gx');
    await c.when('the grab along X', (s) => s.grab === 'Grab along X');
    await c.mouse('mouseMoved', { x: from.x + 80, y: from.y + 10 });
    s = await c.when('the vertex to move', (s) => position(s, v)[0] !== 10);
    assert.deepEqual(position(s, v).slice(1), [10, 15]);
    const dragged = position(s, v);
    await c.mouse('mousePressed', { x: from.x + 80, y: from.y + 10 }, { button: 'left', buttons: 1, clickCount: 1 });
    await c.mouse('mouseReleased', { x: from.x + 80, y: from.y + 10 }, { button: 'left', clickCount: 1 });
    s = await c.when('the click to confirm', (s) => s.grab === null);
    assert.deepEqual(position(s, v), dragged);
    console.log(`Chrome: G X and the pointer: ${dragged}`);
    await c.type('gy9');
    await c.key('Escape', 27);
    s = await c.when('the grab to be cancelled', (s) => s.grab === null);
    assert.deepEqual(position(s, v), dragged);
    await c.click('Undo');
    await c.click('Undo');
    await c.when('the cube again', (s) => s.measures.volume === 8000);

    // Select a face, extrude it.
    await c.type('3');
    await c.when('Face', (s) => s.mode === 'Face');
    const corners = await Promise.all([4, 6].map((k) => c.place(`vertex:${k}`)));
    await c.clickAt({ x: (corners[0].x + corners[1].x) / 2, y: (corners[0].y + corners[1].y) / 2 });
    s = await c.when('one face selected', (s) => s.selection.faces.length === 1);
    assert.deepEqual(s.selection.verts, [4, 5, 6, 7]);
    await c.type('e');
    await c.when('the extrusion', (s) => s.grab === 'Extrude along the normal');
    await c.type('12');
    await c.when('the typed distance', (s) => s.distance?.[2] === 12);
    await c.key('Enter', 13);
    s = await c.when('the extruded cube', (s) => s.grab === null && s.measures.faces === 10);
    assert.deepEqual([s.measures.vertices, s.measures.edges, s.measures.closed], [12, 20, true]);
    near(s.measures.volume, 20 * 20 * 32, 'volume after extruding');
    console.log(`Chrome: face extruded by 12: volume ${s.measures.volume}`);
    await c.shot('extruded');

    // Save, open the saved file, export.
    await c.key('s', 83, undefined, CTRL);
    const saved = await c.downloaded('Untitled.pmesh');
    same(saved.toString(), s.document);
    writeFileSync(join(folder, 'again.pmesh'), saved);
    await c.goto(`${url}?test`);
    await c.when('a new document', (s) => s.measures?.volume === 8000);
    await c.open(join(folder, 'again.pmesh'));
    s = await c.when('the saved file', (s) => s.measures?.volume === 12800 && !s.unsaved);
    assert.equal(s.document, saved.toString());
    console.log('Chrome: the saved file opens as the same document');
    await c.click('Export GLB');
    const info = await validate(await c.downloaded('Untitled.glb'), 'GLB of the extruded cube');
    if (info) assert.equal(info.totalTriangleCount, 20);
    await c.click('Export STL');
    assert.equal((await c.downloaded('Untitled.stl')).length, 84 + 50 * 20);

    // Unknown fields come back from a save, and a modifier that is skipped is mentioned at the export.
    for (const name of ['unknown-key', 'unknown-modifier', 'subdivide-catmull-clark', 'mirror-merge']) {
      const f = fixture(name);
      const file = JSON.parse(f.pmesh).name || 'Untitled';
      await c.open(f.path);
      await c.when(name, (s) => sameDocument(s, f));
      await c.click('Save');
      same((await c.downloaded(`${file}.pmesh`)).toString(), f.pmesh);
      await c.click('Export GLB');
      await validate(await c.downloaded(`${file}.glb`), `GLB of ${name}`);
      if (name === 'unknown-modifier') {
        await c.when('the skipped modifier', (s) => s.dialog?.lines[0].includes('from-the-future'));
        await c.click('Close');
      }
      if (name.startsWith('subdivide')) await c.shot('subdivided');
    }

    // A dropped file opens too.
    const drop = `(() => {
      const data = new DataTransfer();
      data.items.add(new File([${JSON.stringify(fixture('array-3').pmesh)}], 'dropped.pmesh'));
      const options = { dataTransfer: data, bubbles: true, cancelable: true };
      document.getElementById('app').dispatchEvent(new DragEvent('drop', options));
    })()`;
    await c.run(drop);
    await c.when('the dropped file', (s) => sameDocument(s, fixture('array-3')));

    // The mouse in the view.
    const start = (await c.state()).camera;
    await c.drag('middle', 100, 40);
    const turned = (await c.state()).camera;
    near(turned.yaw, start.yaw - 40, 'yaw after a drag', 1e-3);
    near(turned.pitch, start.pitch + 16, 'pitch after a drag', 1e-3);
    await c.drag('middle', 60, 0, SHIFT);
    const moved = (await c.state()).camera;
    assert.notDeepEqual(moved.target, turned.target);
    assert.equal(moved.yaw, turned.yaw);
    await c.mouse('mouseWheel', await c.place('viewport'), { deltaX: 0, deltaY: -240 });
    await c.when('a closer view', (s) => s.camera.height < moved.height * 0.9);
    // The wheel eases out; wait until it has.
    let height;
    await c.when('the wheel to stop', (s) => height === (height = s.camera.height));
    await sleep(300);
    await c.key('Home', 36);
    await c.when('everything in view again', (s) => Math.abs(s.camera.height - start.height) < 1e-6);
    console.log('Chrome: orbit, pan, zoom and fit passed');

    // On a phone the panels go below the view.
    const phone = { width: 390, height: 844, deviceScaleFactor: 1, mobile: true };
    await c.send('Emulation.setDeviceMetricsOverride', phone);
    await c.when('the narrow layout', (s) => s.places.viewport[2] === 390);
    // A frame that is still due would hide a missing one.
    await sleep(1000);
    // Then only the pixel ratio changes, as by zooming the page. Not both at once: emulated, the size of the
    // canvas is reported without the ratio. The page notices the ratio when Chrome next draws.
    await c.send('Emulation.setDeviceMetricsOverride', { ...phone, deviceScaleFactor: 2 });
    await until('the finer canvas', async () => {
      await c.send('Page.captureScreenshot', { format: 'png' });
      return (await c.run('document.getElementById("app").width')) === 780;
    });
    await sleep(250);
    assert.equal((await c.state()).places.viewport[2], 390);
    // A blank page compresses to a few kilobytes.
    const { data } = await c.send('Page.captureScreenshot', { format: 'png' });
    assert.ok(data.length > 30_000, 'the page is blank after a change of the pixel ratio');
    await c.shot('phone');
    c.noComplaints();
    console.log('Chrome: interface passed, no messages in the console');

    // After a crash the page says so and still has the document.
    await c.run('try { window.wasmBindings.test_crash() } catch {}');
    assert.match(await c.run('document.getElementById("message").textContent'), /The app has crashed/);
    await c.run('document.querySelector("#message a").click()');
    same((await c.downloaded('recovered.pmesh')).toString(), fixture('array-3').pmesh);
    console.log('Chrome: the document survives a crash');

    c.complaints = [];
    await c.send('Emulation.clearDeviceMetricsOverride');
    await testFeedbackInChrome(c, url, folder);
  } finally {
    await c.stop();
  }
}

// --------------------------------------------------------------------------------------------- Firefox

async function testFirefox(url) {
  const driver = spawn(process.env.GECKODRIVER ?? 'geckodriver', ['--port', '0'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  let session;
  let call;
  try {
    let log = '';
    driver.stdout.on('data', (d) => {
      log += d;
    });
    const address = await until('geckodriver', () => log.match(/Listening on (\S+:\d+)/)?.[1]);
    call = async (method, path, body) => {
      const headers = { 'content-type': 'application/json' };
      const response = await fetch(`http://${address}${path}`, { method, headers, body: body && JSON.stringify(body) });
      const { value } = await response.json();
      if (value?.error) throw new Error(`${value.error}: ${value.message}`);
      return value;
    };
    const capabilities = { alwaysMatch: { 'moz:firefoxOptions': { args: ['-headless'] } } };
    session = `/session/${(await call('POST', '/session', { capabilities })).sessionId}`;
    const run = (script, ...args) => call('POST', `${session}/execute/sync`, { script, args });

    await call('POST', `${session}/url`, { url: `${url}?selftest=1` });
    const result = await until('the self-test', () => run('return document.body?.dataset.selftest'));
    console.log(`Firefox: self-test ${result}`);
    reportFixtures('Firefox', await run(`return (${CHECK_FIXTURES})(arguments[0])`, fixtures));
    assert.deepEqual(JSON.parse(result), { ok: true });

    await call('POST', `${session}/url`, { url: `${url}?test` });
    const state = async () => JSON.parse((await run(`return ${READY} ? window.wasmBindings.test_snapshot() : ''`)) || 'null');
    const when = (what, test) =>
      until(what, async () => {
        const s = await state();
        return s && test(s) && s;
      });
    const press = async (text) => {
      const actions = [...text].flatMap((value) => [
        { type: 'keyDown', value },
        { type: 'keyUp', value },
        { type: 'pause', duration: 60 },
      ]);
      await call('POST', `${session}/actions`, { actions: [{ type: 'key', id: 'keyboard', actions }] });
    };
    await when('the first frame', (s) => s.measures?.volume === 8000);
    await press('\uE004');
    let s = await when('Edit Mode', (s) => s.editing && s.places['vertex:6']);
    const [x, y] = s.places['vertex:6'];
    const actions = [
      {
        type: 'pointer',
        id: 'mouse',
        actions: [
          { type: 'pointerMove', x: Math.round(x), y: Math.round(y) },
          { type: 'pause', duration: 60 },
          { type: 'pointerDown', button: 0 },
          { type: 'pause', duration: 60 },
          { type: 'pointerUp', button: 0 },
        ],
      },
    ];
    await call('POST', `${session}/actions`, { actions });
    await when('one vertex selected', (s) => String(s.selection.verts) === '6');
    await press('gz5\uE007');
    s = await when('the grab to end', (s) => s.grab === null && s.unsaved);
    assert.deepEqual(position(s, 6), [10, 10, 15]);
    if (process.env.SHOTS) {
      const data = await call('GET', `${session}/screenshot`);
      writeFileSync(join(process.env.SHOTS, 'firefox.png'), Buffer.from(data, 'base64'));
    }
    assert.equal(await run('return document.getElementById("message").textContent'), '');
    console.log(`Firefox: vertex 6 after G Z 5 Enter: ${position(s, 6)}`);

    // The feedback form, after dropping in a document whose name must not get out.
    const drop = (text) => {
      const data = new DataTransfer();
      data.items.add(new File([text], 'private-file.pmesh'));
      document.getElementById('app').dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
    };
    await call('POST', `${session}/url`, { url: `${url}?test` });
    await until('a new document', state);
    await run(`(${drop})(arguments[0])`, PRIVATE);
    await until('the private document', async () => (await state()).document.includes('Secret plans'));
    await sleep(300);
    const act = (type, id, actions) => call('POST', `${session}/actions`, { actions: [{ type, id, actions }] });
    const browser = {
      run: (expression) => run(`return (0, eval)(arguments[0])`, expression),
      state,
      screenshot: () => call('GET', `${session}/screenshot`),
      click: async (name) => {
        const [x, y, w, h] = (await state()).places[name];
        await act('pointer', 'mouse', [
          { type: 'pointerMove', x: Math.round(x + w / 2), y: Math.round(y + h / 2) },
          { type: 'pause', duration: 60 },
          { type: 'pointerDown', button: 0 },
          { type: 'pause', duration: 60 },
          { type: 'pointerUp', button: 0 },
        ]);
      },
      press: async (value, ctrl = false) => {
        const keys = ctrl ? ['\uE009', value] : [value];
        const down = keys.map((value) => ({ type: 'keyDown', value }));
        await act('key', 'keyboard', [...down, ...down.toReversed().map((k) => ({ ...k, type: 'keyUp' }))]);
      },
    };
    await testFeedback('Firefox', browser, service, FEEDBACK);
  } finally {
    if (session) await call('DELETE', session).catch(() => {});
    driver.kill();
  }
}

const browsers = process.argv.length > 2 ? process.argv.slice(2) : ['chrome', 'firefox'];
const folder = mkdtempSync(join(tmpdir(), 'pocketmesh-'));
const { server, url } = await serve();
try {
  if (browsers.includes('chrome')) await testChrome(url, folder);
  if (browsers.includes('firefox')) await testFirefox(url);
} finally {
  server.closeAllConnections();
  server.close();
  rmSync(folder, { recursive: true, force: true });
}

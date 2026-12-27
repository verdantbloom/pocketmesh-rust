// The feedback form in a real browser, against the stand-in for the feedback service in run.mjs. Never a real one.

import assert from 'node:assert/strict';
import { readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** In the page: compares two pictures of the window, inside `view` and inside `name`, both [x, y, width, height]. */
const COMPARE = `async (picture, screen, view, name) => {
  const read = async (url) => {
    const image = new Image();
    image.src = url;
    await image.decode();
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [innerWidth, innerHeight];
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(image, 0, 0, innerWidth, innerHeight);
    return (x, y) => [...context.getImageData(x, y, 1, 1).data.slice(0, 3)];
  };
  const far = (p, q) => Math.max(...p.map((c, k) => Math.abs(c - q[k])));
  const [one, two] = [await read(picture), await read(screen)];
  let [same, all] = [0, 0];
  for (let i = 1; i < 50; i++)
    for (let j = 1; j < 50; j++) {
      const at = [view[0] + (view[2] * i) / 50, view[1] + (view[3] * j) / 50];
      all++;
      if (far(one(...at), two(...at)) <= 24) same++;
    }
  const y = view[1] + view[3] / 2 + 9;
  const solid = far(one(view[0] + view[2] / 2 + 9, y), one(view[0] + 12, y));
  // How much the pixels of the name differ from the one beside it.
  const contrast = (pixel) => {
    let most = 0;
    for (let x = name[0] + 5; x < name[0] + name[2] - 5; x++)
      for (let y = name[1] + 5; y < name[1] + name[3] - 5; y++) most = Math.max(most, far(pixel(x, y), pixel(name[0] + 4, name[1] + 5)));
    return most;
  };
  return { same: same / all, solid, nameInPicture: contrast(one), nameOnScreen: contrast(two) };
}`;

/**
 * `browser` has: run(expression), click(name of a place in the app), state(), press(key), screenshot() as base64 PNG,
 * and open(file text) for a document. `service` is { reports, status }.
 */
export async function testFeedback(name, browser, service, { app, title, nameField, triangles, count }) {
  const { run, click } = browser;
  const until = async (what, expression) => {
    for (let i = 0; i < 400; i++) {
      const value = await run(expression);
      if (value) return value;
      await sleep(25);
    }
    throw new Error(`${name}: waited for ${what}; the form says: ${await run(`document.querySelector('.fbi-sheet')?.innerText ?? 'nothing'`)}`);
  };
  const openForm = async () => {
    await click('Feedback');
    await until('the form', `!!document.querySelector('.fbi-sheet textarea')`);
    // The form ignores clicks in its first half second, in case they were meant for the app.
    await sleep(600);
    await until('the picture', `document.querySelector('.fbi-check img')?.naturalWidth > 0`);
  };
  const type = (text) => run(`{ const t = document.querySelector('.fbi-sheet textarea'); t.value = ${JSON.stringify(text)}; t.dispatchEvent(new Event('input')); }`);
  const press = (words) => run(`[...document.querySelectorAll('.fbi-sheet button')].find((b) => b.textContent === '${words}').click()`);
  const thanks = async (words) => {
    await until(words, `document.querySelector('.fbi-sheet h2')?.textContent === '${words}'`);
    await press('OK');
    await until('the form to close', `!document.querySelector('.fbi-sheet')`);
  };
  const save = (file, base64) => {
    if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, file), Buffer.from(base64, 'base64'));
  };

  await run(`document.addEventListener('securitypolicyviolation', (e) => { document.body.dataset.violation = e.violatedDirective + ' ' + e.blockedURI; })`);
  service.reports.length = 0;
  service.status = 200;
  await sleep(300);
  const screen = `data:image/png;base64,${await browser.screenshot()}`;
  const { places } = await browser.state();

  // Words, a chip and the picture, with the solid in it and without the name of the document.
  await openForm();
  const words = await run(`document.querySelector('.fbi-sheet').innerText`);
  assert.match(words, /Your message and picture will be public on GitHub.*Leave out anything private\./s);
  for (const chip of ['Bug', 'Idea', 'I love it', 'Confusing', 'Too slow']) assert.ok(words.includes(chip), chip);
  await type('The hole is on the wrong side');
  await press('Too slow');
  save(`${app}-form-${name}.png`, await browser.screenshot());
  assert.equal(service.reports.length, 0, 'something was sent before Send');
  await press('Send');
  await thanks('Thank you! Sent.');
  assert.equal(service.reports.length, 1);
  const { image, ...report } = service.reports[0];
  assert.deepEqual([report.app, report.title, report.version], [app, title, '0.1.0']);
  assert.deepEqual([report.text, report.chip], ['The hole is on the wrong side', 'slow']);
  assert.deepEqual(report.state, { renderer: 'egui, WebGL2', [count]: 1, triangles, errors: [] });
  assert.doesNotMatch(JSON.stringify(report), /Secret|private-file/);
  save(`${app}-picture-${name}.jpg`, image.split(',')[1]);
  const seen = await run(`(${COMPARE})(${[image, screen, places.viewport, places[nameField]].map((v) => JSON.stringify(v)).join()})`);
  console.log(`${name}: feedback picture: ${(100 * seen.same).toFixed(1)} % of the view as on the screen, solid against background ${seen.solid}, name ${seen.nameOnScreen} on the screen and ${seen.nameInPicture} in the picture`);
  // Thin lines differ a little: the picture is made smaller.
  assert.ok(seen.same > 0.95 && seen.solid > 30, 'the solid is not in the picture');
  assert.ok(seen.nameOnScreen > 60 && seen.nameInPicture < 20, 'the name is in the picture');
  // The name is back on the screen.
  await sleep(200);
  await run('window.wasmBindings.drew_without_names()');
  await sleep(200);
  assert.equal(await run('window.wasmBindings.drew_without_names()'), false);

  // Unticked, the picture stays here.
  await openForm();
  await run(`document.querySelector('.fbi-pic').click()`);
  await press('Bug');
  await press('Send');
  await thanks('Thank you! Sent.');
  assert.equal(service.reports.length, 2);
  assert.equal(service.reports[1].image, null);
  assert.ok(!JSON.stringify(service.reports[1]).includes('data:image'));

  // Keys typed in the form do nothing in the app.
  const appState = async () => {
    const { milliseconds, ...rest } = await browser.state();
    return rest;
  };
  await openForm();
  const before = await appState();
  const keys = async () => {
    for (const key of ['1', 'g', 'a', 'x', 'f', '5']) await browser.press(key);
    await browser.press('s', true);
  };
  await keys(); // on the form itself, as it opens
  await run(`document.querySelector('.fbi-sheet textarea').focus()`);
  await keys();
  assert.equal(await run(`document.querySelector('.fbi-sheet textarea').value`), '1gaxf5');
  await run(`document.querySelector('.fbi-chips button').focus()`);
  await keys();
  await run('document.activeElement.blur()');
  await keys(); // even when nothing has the focus
  await sleep(200);
  assert.deepEqual(await appState(), before);
  if (browser.downloads) assert.deepEqual(readdirSync(browser.downloads), []);

  // A server without the service, then a service that is down.
  service.status = 404;
  await press('Send');
  await until('the failure', `document.querySelector('.fbi-note')?.textContent.startsWith('This could not be sent.')`);
  assert.equal(await run(`document.querySelector('.fbi-sheet textarea').value`), '1gaxf5');
  service.status = 503;
  await press('Send');
  await until('the promise to send later', `document.querySelector('.fbi-sheet')?.innerText.includes('It could not be sent right now.')`);
  await thanks('Thank you!');
  await run('localStorage.clear()');
  service.status = 200;

  assert.equal(await run('document.body.dataset.violation ?? null'), null, 'against the content policy');
  assert.equal(await run(`document.getElementById('message').textContent`), '');
  console.log(`${name}: feedback form passed`);
}

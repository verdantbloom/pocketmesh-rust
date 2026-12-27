// Starts the app. A file of its own, because a strict content security policy forbids scripts inside the page.
// Trunk writes the names of the built files into the tag that loads this.
const { js, wasm } = document.querySelector('script[data-wasm]').dataset;
try {
  const bindings = await import(new URL(js, document.baseURI).href);
  window.wasmBindings = bindings;
  await bindings.default({ module_or_path: new URL(wasm, document.baseURI).href });
} catch (error) {
  // The app shows its own message when it crashes; this is for a browser or a server that cannot start it.
  const message = document.getElementById('message');
  if (message.hidden) {
    message.textContent = `The app could not start. ${error}`;
    message.hidden = false;
  }
  throw error;
}

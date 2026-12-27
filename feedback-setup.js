// Connects the feedback form in feedback/ to the app. Runs before the app has started, so it looks for it late.
const app = () => window.wasmBindings;

/**
 * The whole app is one WebGL canvas, which is empty again once the browser has shown it. So this waits for a frame
 * without the document name and returns within that frame: the app asked for its frame first and has drawn by then.
 */
async function beforePicture() {
  const showNames = () => app().hide_names(false);
  app().hide_names(true);
  const end = performance.now() + 2500;
  while (performance.now() < end) {
    await new Promise(requestAnimationFrame);
    if (app().drew_without_names()) return showNames;
  }
  showNames();
  return false;
}

window.FeedbackIntake?.configure({
  title: 'pocketmesh',
  version: () => app().version(),
  getState: () => JSON.parse(app().feedback_state()),
  beforePicture,
  chips: [
    ['bug', 'Bug'],
    ['idea', 'Idea'],
    ['love', 'I love it'],
    ['confusing', 'Confusing'],
    ['slow', 'Too slow'],
  ],
  texts: {
    title: 'Feedback',
    placeholder: 'What happened, or what would you like?',
    notice:
      'Your message and picture will be public on GitHub, with the app version and your browser type. Leave out anything private.',
    failed: 'This could not be sent. Nothing has left your device, and your words are still here.',
  },
});

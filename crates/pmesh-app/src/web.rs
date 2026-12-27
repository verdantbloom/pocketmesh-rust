//! The browser side: start, files, downloads, and the hooks for the browser tests.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pmesh_core::conformance;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, HtmlAnchorElement, HtmlCanvasElement, HtmlInputElement};

use crate::{App, Inbox, IncomingFile, Platform, selftest};

thread_local! {
    /// The document as text, and whether it has unsaved changes. Outside the app, to survive a crash.
    static COPY: RefCell<(String, bool)> = const { RefCell::new((String::new(), false)) };
    /// What a feedback report says about the app, after the last frame.
    static FEEDBACK_STATE: RefCell<String> = const { RefCell::new(String::new()) };
    static NAMES_HIDDEN: Cell<bool> = const { Cell::new(false) };
    static DREW_WITHOUT_NAMES: Cell<bool> = const { Cell::new(false) };
    static CONTEXT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    static SNAPSHOT: RefCell<String> = const { RefCell::new(String::new()) };
}

#[wasm_bindgen]
extern "C" {
    /// From feedback/feedback.js. Fails when that did not load.
    #[wasm_bindgen(catch, js_namespace = FeedbackIntake, js_name = open)]
    fn open_feedback_form() -> Result<JsValue, JsValue>;
}

fn document() -> Document {
    web_sys::window().and_then(|w| w.document()).expect("a page")
}

fn has_flag(name: &str) -> bool {
    let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
    search.trim_start_matches('?').split('&').any(|flag| flag.split('=').next() == Some(name))
}

fn text_of(e: &JsValue) -> String {
    e.as_string()
        .or_else(|| Some(e.dyn_ref::<js_sys::Error>()?.message().into()))
        .unwrap_or_else(|| format!("{e:?}"))
}

/// Shows a message instead of the app.
fn show_failure(text: &str) {
    if let Some(element) = document().get_element_by_id("message") {
        element.set_text_content(Some(text));
        let _ = element.remove_attribute("hidden");
    }
}

/// A link that downloads `content` when clicked.
fn download_link(file_name: &str, mime: &str, content: &[u8]) -> Result<HtmlAnchorElement, JsValue> {
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(content));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let link: HtmlAnchorElement = document().create_element("a")?.unchecked_into();
    link.set_href(&web_sys::Url::create_object_url_with_blob(&blob)?);
    link.set_download(file_name);
    Ok(link)
}

struct Browser {
    ctx: egui::Context,
    inbox: Inbox,
}

impl Browser {
    fn deliver(&self, name: String, content: impl Future<Output = Result<Vec<u8>, String>> + 'static) {
        let (ctx, inbox) = (self.ctx.clone(), self.inbox.clone());
        spawn_local(async move {
            let content = content.await;
            inbox.borrow_mut().push(IncomingFile { name, content });
            ctx.request_repaint();
        });
    }
}

async fn read(file: web_sys::File) -> Result<Vec<u8>, String> {
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await.map_err(|e| text_of(&e))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

impl Platform for Rc<Browser> {
    fn choose_file(&self) {
        let input: HtmlInputElement = match document().create_element("input") {
            Ok(element) => element.unchecked_into(),
            Err(e) => return log::error!("{}", text_of(&e)),
        };
        input.set_type("file");
        input.set_accept(".pmesh,.json,application/json");
        let (browser, picker) = (self.clone(), input.clone());
        let on_change = Closure::once_into_js(move || {
            if let Some(file) = picker.files().and_then(|files| files.get(0)) {
                browser.deliver(file.name(), read(file));
            }
        });
        input.set_onchange(Some(on_change.unchecked_ref()));
        input.click();
    }

    fn download(&self, file_name: &str, mime: &str, content: &[u8]) {
        match download_link(file_name, mime, content) {
            Ok(link) => {
                link.click();
                // The browser needs the address a little longer.
                let release = Closure::once_into_js(move || {
                    let _ = web_sys::Url::revoke_object_url(&link.href());
                });
                if let Some(window) = web_sys::window() {
                    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                        release.unchecked_ref(),
                        60_000,
                    );
                }
            }
            Err(e) => log::error!("The download failed: {}", text_of(&e)),
        }
    }

    fn open_feedback(&self) -> bool {
        open_feedback_form().is_ok()
    }

    fn keep_copy(&self, text: &str, unsaved: bool) {
        COPY.with_borrow_mut(|copy| *copy = (text.into(), unsaved));
    }
}

struct Shell {
    app: App<Rc<Browser>>,
    browser: Rc<Browser>,
    test: bool,
    selftest: bool,
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        for file in ui.input(|i| i.raw.dropped_files.clone()) {
            let name = file.path().to_string_lossy().into_owned();
            self.browser.deliver(name, async move { file.bytes_async().await });
        }
        self.app.names_hidden = NAMES_HIDDEN.get();
        self.app.ui(ui);
        if self.app.names_hidden {
            DREW_WITHOUT_NAMES.set(true);
        }
        FEEDBACK_STATE.set(self.app.feedback_state());
        if self.test {
            SNAPSHOT.set(self.app.snapshot());
        }
        if self.selftest {
            // The callback that draws runs after this, so the pixel is there in the second frame.
            if let Some(pixel) = self.app.probe() {
                let drawn = self.app.differs_from_background(pixel, ui.theme());
                let drawn = if drawn { Ok(()) } else { Err(format!("nothing was drawn: {pixel:?}")) };
                report_selftest(selftest::run().and(drawn));
                self.selftest = false;
            }
            ui.request_repaint();
        }
    }
}

/// Leaves the result where a script outside the page can read it.
fn report_selftest(result: Result<(), String>) {
    let json = match result {
        Ok(()) => serde_json::json!({ "ok": true }),
        Err(e) => serde_json::json!({ "ok": false, "error": e }),
    };
    let json = json.to_string();
    document().set_title(&json);
    if let Some(body) = document().body() {
        let _ = body.set_attribute("data-selftest", &json);
    }
}

/// Says that the app crashed and offers the document, which is otherwise lost.
fn on_panic(info: &std::panic::PanicHookInfo<'_>) {
    show_failure(&format!("The app has crashed. Reload the page to start again. {info}"));
    let copy = COPY.with(|copy| copy.try_borrow().map(|c| c.0.clone()).unwrap_or_default());
    if let (Some(message), Ok(link)) = (
        document().get_element_by_id("message"),
        download_link("recovered.pmesh", "application/json", copy.as_bytes()),
    ) {
        link.set_text_content(Some("Download your document"));
        let _ = message.append_child(&link);
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(on_panic));
    let _ = eframe::WebLogger::init(log::LevelFilter::Warn);

    let warn = Closure::<dyn Fn(web_sys::BeforeUnloadEvent)>::new(|event: web_sys::BeforeUnloadEvent| {
        if COPY.with_borrow(|copy| copy.1) {
            event.prevent_default();
        }
    });
    if let Some(window) = web_sys::window() {
        let _ = window.add_event_listener_with_callback("beforeunload", warn.as_ref().unchecked_ref());
    }
    warn.forget();

    spawn_local(async {
        let canvas: HtmlCanvasElement =
            document().get_element_by_id("app").expect("the page has a canvas").unchecked_into();
        let observed = canvas.clone();
        let options = eframe::WebOptions {
            webgl_context_option: eframe::WebGlContextOption::WebGl2,
            ..Default::default()
        };
        let create = move |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
            if let Err(e) = repaint_after_resize(&observed, cc.egui_ctx.clone()) {
                log::error!("{}", text_of(&e));
            }
            CONTEXT.set(Some(cc.egui_ctx.clone()));
            let inbox = Inbox::default();
            let browser = Rc::new(Browser { ctx: cc.egui_ctx.clone(), inbox: inbox.clone() });
            let app = App::new(&cc.egui_ctx, browser.clone(), inbox);
            Ok(Box::new(Shell { app, browser, test: has_flag("test"), selftest: has_flag("selftest") }))
        };
        if let Err(e) = eframe::WebRunner::new().start(canvas, options, Box::new(create)).await {
            let text = format!("This app needs WebGL2, which this browser does not offer. {}", text_of(&e));
            show_failure(&text);
            if has_flag("selftest") {
                report_selftest(selftest::run().and(Err(text)));
            }
        }
    });
}

/// Draws again when the size of the canvas changes, which clears it. When the pixel ratio changes, as by zooming
/// the page, eframe 0.38.1 sets the size without drawing.
fn repaint_after_resize(canvas: &HtmlCanvasElement, ctx: egui::Context) -> Result<(), JsValue> {
    let repaint = Closure::<dyn Fn()>::new(move || ctx.request_repaint()).into_js_value();
    let options = web_sys::MutationObserverInit::new();
    options.set_attributes(true);
    web_sys::MutationObserver::new(repaint.unchecked_ref())?.observe_with_options(canvas, &options)
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").into()
}

/// What a feedback report says about the app, as JSON.
#[wasm_bindgen]
pub fn feedback_state() -> String {
    FEEDBACK_STATE.with_borrow(Clone::clone)
}

/// Leaves the document name out of the window, or shows it again, from the next frame on.
#[wasm_bindgen]
pub fn hide_names(on: bool) {
    NAMES_HIDDEN.set(on);
    DREW_WITHOUT_NAMES.set(false);
    if let Some(ctx) = CONTEXT.with_borrow(Clone::clone) {
        ctx.request_repaint();
    }
}

/// Whether a frame without the document name was drawn since the last call.
#[wasm_bindgen]
pub fn drew_without_names() -> bool {
    DREW_WITHOUT_NAMES.take()
}

/// State of the app after the last frame, when the page was opened with `?test`.
#[wasm_bindgen]
pub fn test_snapshot() -> String {
    SNAPSHOT.with_borrow(Clone::clone)
}

/// Crashes a page that was opened with `?test`, to see that the document survives.
#[wasm_bindgen]
pub fn test_crash() {
    assert!(!has_flag("test"), "crash on request");
}

/// Runs one shared fixture. The result starts with `pass` or `FAIL`.
#[wasm_bindgen]
pub fn check_fixture(pmesh: &str, expected: &str) -> String {
    match conformance::check(pmesh, expected) {
        Ok(line) => format!("pass {line}"),
        Err(line) => format!("FAIL {line}"),
    }
}

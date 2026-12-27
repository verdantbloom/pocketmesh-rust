use std::cell::RefCell;
use std::rc::Rc;

/// What the app needs from the place it runs in.
pub trait Platform {
    /// Lets the user pick a document. It arrives in the inbox later, or never.
    fn choose_file(&self);
    fn download(&self, file_name: &str, mime: &str, content: &[u8]);
    /// Opens the feedback form over the app. False when there is none.
    fn open_feedback(&self) -> bool;
    /// Called with every new document before it is evaluated, so that a crash cannot lose it.
    fn keep_copy(&self, text: &str, unsaved: bool);
}

pub struct IncomingFile {
    pub name: String,
    pub content: Result<Vec<u8>, String>,
}

/// Files on their way to the app, which looks here every frame.
pub type Inbox = Rc<RefCell<Vec<IncomingFile>>>;

//! Log lines go to a callback the caller supplies, each with a level and a fixed name for its kind.
//! They hold counts, timings and error codes only.

pub use eds_calendar::{Level, LogSink, discard};

#[derive(Clone)]
pub(crate) struct Log(pub(crate) LogSink);

impl Log {
    pub(crate) fn error(&self, kind: &'static str, msg: &str) {
        (self.0)(Level::Error, kind, msg);
    }

    pub(crate) fn warning(&self, kind: &'static str, msg: &str) {
        (self.0)(Level::Warning, kind, msg);
    }

    pub(crate) fn info(&self, kind: &'static str, msg: &str) {
        (self.0)(Level::Info, kind, msg);
    }

    pub(crate) fn debug(&self, kind: &'static str, msg: &str) {
        (self.0)(Level::Debug, kind, msg);
    }
}

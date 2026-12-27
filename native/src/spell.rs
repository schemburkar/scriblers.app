use std::ops::Range;
use std::sync::Arc;

pub type Misspellings = Arc<[Range<usize>]>;

#[cfg(not(windows))]
pub fn check(_: &str, _: &eframe::egui::Context) -> Option<Misspellings> {
    None
}

#[cfg(windows)]
mod platform {
    use super::{Misspellings, Range};
    use eframe::egui::{Context, ViewportId};
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet, VecDeque},
        sync::mpsc,
    };
    use windows::{
        Win32::{Globalization::*, System::Com::*},
        core::{HSTRING, PCWSTR, w},
    };

    const COMPLETED_LIMIT: usize = 2048;
    const PENDING_LIMIT: usize = 128;
    type Request = (String, Context, ViewportId);
    type Answer = (String, Misspellings);
    struct Cache {
        tx: mpsc::SyncSender<Request>,
        rx: mpsc::Receiver<Answer>,
        entries: HashMap<String, Misspellings>,
        pending: HashSet<String>,
        order: VecDeque<String>,
    }
    thread_local! { static CACHE:RefCell<Cache>=RefCell::new(Cache::new()); }
    impl Cache {
        fn new() -> Self {
            let (tx, work) = mpsc::sync_channel::<Request>(PENDING_LIMIT);
            let (done, rx) = mpsc::channel();
            std::thread::spawn(move || {
                // All COM objects are created, used and released on this worker.
                unsafe {
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                        return;
                    }
                    if let Ok(checker) = create() {
                        for (text, ctx, viewport) in work {
                            let ranges = errors(&checker, &text).unwrap_or_default().into();
                            if done.send((text, ranges)).is_err() {
                                break;
                            }
                            ctx.request_repaint_of(viewport);
                        }
                    }
                    CoUninitialize();
                }
            });
            Self {
                tx,
                rx,
                entries: HashMap::new(),
                pending: HashSet::new(),
                order: VecDeque::new(),
            }
        }
    }
    pub fn suggestions(word: &str) -> Vec<String> {
        let mut result = vec![];
        // Called only on a background thread in response to a context click.
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return result;
            }
            if let Ok(checker) = create()
                && errors(&checker, word).is_ok_and(|ranges| !ranges.is_empty())
                && let Ok(words) = checker.Suggest(&HSTRING::from(word))
            {
                for _ in 0..5 {
                    let mut next = [windows::core::PWSTR::null()];
                    let mut count = 0;
                    if words.Next(&mut next, Some(&mut count)).is_err() || count == 0 {
                        break;
                    }
                    if let Ok(s) = next[0].to_string() {
                        result.push(s)
                    }
                    CoTaskMemFree(Some(next[0].as_ptr().cast()));
                }
            }
            CoUninitialize();
        }
        result
    }
    fn create() -> windows::core::Result<ISpellChecker> {
        unsafe {
            let factory: ISpellCheckerFactory =
                CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut locale = [0u16; 85];
            GetUserDefaultLocaleName(&mut locale);
            factory
                .CreateSpellChecker(PCWSTR(locale.as_ptr()))
                .or_else(|_| factory.CreateSpellChecker(w!("en-US")))
        }
    }
    fn errors(checker: &ISpellChecker, text: &str) -> windows::core::Result<Vec<Range<usize>>> {
        unsafe {
            let iter = checker.Check(&HSTRING::from(text))?;
            let mut ranges = vec![];
            let mut positions = Vec::with_capacity(text.len() + 1);
            for (i, c) in text.chars().enumerate() {
                positions.extend(std::iter::repeat_n(i, c.len_utf16()))
            }
            positions.push(text.chars().count());
            loop {
                let mut error = None;
                iter.Next(&mut error).ok()?;
                let Some(error) = error else { break };
                let a = error.StartIndex()? as usize;
                let b = a + error.Length()? as usize;
                if b < positions.len() {
                    ranges.push(positions[a]..positions[b])
                }
            }
            Ok(ranges)
        }
    }
    pub fn check(text: &str, ctx: &Context) -> Option<Misspellings> {
        if text.trim().is_empty() || text.len() > 8192 {
            return None;
        }
        CACHE.with_borrow_mut(|c| {
            for (key, value) in c.rx.try_iter() {
                c.pending.remove(&key);
                if c.order.len() == COMPLETED_LIMIT
                    && let Some(oldest) = c.order.pop_front()
                {
                    c.entries.remove(&oldest);
                }
                c.order.push_back(key.clone());
                c.entries.insert(key, value);
            }
            if let Some(value) = c.entries.get(text) {
                return Some(value.clone());
            }
            if c.pending.len() < PENDING_LIMIT
                && !c.pending.contains(text)
                && c.tx
                    .try_send((text.to_owned(), ctx.clone(), ctx.viewport_id()))
                    .is_ok()
            {
                c.pending.insert(text.to_owned());
            }
            None
        })
    }
}
#[cfg(windows)]
pub use platform::{check, suggestions};
#[cfg(not(windows))]
pub fn suggestions(_: &str) -> Vec<String> {
    vec![]
}

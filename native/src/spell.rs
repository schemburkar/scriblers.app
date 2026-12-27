use std::ops::Range;

#[cfg(not(windows))]
pub fn check(_: &str) -> Vec<Range<usize>> {
    vec![]
}

#[cfg(windows)]
mod platform {
    use super::Range;
    use std::{cell::RefCell, collections::HashMap, sync::mpsc};
    use windows::{
        Win32::{Globalization::*, System::Com::*},
        core::{HSTRING, PCWSTR, w},
    };

    type Answer = (String, Vec<Range<usize>>);
    struct Cache {
        tx: mpsc::SyncSender<String>,
        rx: mpsc::Receiver<Answer>,
        entries: HashMap<String, Vec<Range<usize>>>,
    }
    thread_local! { static CACHE:RefCell<Cache>=RefCell::new(Cache::new()); }
    impl Cache {
        fn new() -> Self {
            let (tx, work) = mpsc::sync_channel::<String>(128);
            let (done, rx) = mpsc::channel();
            std::thread::spawn(move || {
                // All COM objects are created, used and released on this worker.
                unsafe {
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                        return;
                    }
                    if let Ok(checker) = create() {
                        for text in work {
                            let ranges = errors(&checker, &text).unwrap_or_default();
                            if done.send((text, ranges)).is_err() {
                                break;
                            }
                        }
                    }
                    CoUninitialize();
                }
            });
            Self {
                tx,
                rx,
                entries: HashMap::new(),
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
    pub fn check(text: &str) -> Vec<Range<usize>> {
        if text.trim().is_empty() || text.len() > 8192 {
            return vec![];
        }
        CACHE.with_borrow_mut(|c| {
            if c.entries.len() > 2048 {
                c.entries.clear()
            }
            for (key, value) in c.rx.try_iter() {
                c.entries.insert(key, value);
            }
            if let Some(value) = c.entries.get(text) {
                return value.clone();
            }
            if c.tx.try_send(text.to_owned()).is_ok() {
                c.entries.insert(text.to_owned(), vec![]);
            }
            vec![]
        })
    }
}
#[cfg(windows)]
pub use platform::{check, suggestions};
#[cfg(not(windows))]
pub fn suggestions(_: &str) -> Vec<String> {
    vec![]
}

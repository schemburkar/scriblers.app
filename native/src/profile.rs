//! Opt in with SCRIBLERS_FRAME_LOG. No document text, paths or key values are logged.
use eframe::egui;
use std::{cell::RefCell, fs::File, io::Write, time::Instant};

struct Trace {
    file: File,
    start: Instant,
}

thread_local! {
    static TRACE: RefCell<Option<Trace>> = RefCell::new(
        std::env::var_os("SCRIBLERS_FRAME_LOG")
            .and_then(|path| File::create(path).ok())
            .map(|file| Trace { file, start: Instant::now() })
    );
}

#[cfg(windows)]
fn thread_cpu() -> (u32, u64) {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
        fn GetThreadTimes(
            thread: *mut c_void,
            created: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let (mut created, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
    // FILETIME is two DWORDs. Each output has eight bytes of aligned storage.
    unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        );
        (GetCurrentThreadId(), (kernel + user) / 10)
    }
}

pub fn frame(ctx: &egui::Context, draw: impl FnOnce()) {
    TRACE.with(|slot| {
        let mut trace = slot.borrow_mut();
        let Some(t) = trace.as_mut() else { return draw() };
        let (focused, minimized, events) = ctx.input(|i| (i.focused, i.viewport().minimized, i.events.len()));
        let causes = ctx.repaint_causes();
        let start = Instant::now();
        draw();
        let draw_us = start.elapsed().as_micros();
        #[cfg(windows)]
        let (tid, cpu_us) = thread_cpu();
        #[cfg(not(windows))]
        let (tid, cpu_us) = (0, 0);
        let _ = writeln!(t.file, "{} tid={tid} cpu_us={cpu_us} draw_us={draw_us} focused={focused} minimized={minimized:?} events={events} causes={causes:?}", t.start.elapsed().as_micros());
    });
}

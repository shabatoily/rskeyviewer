use super::render::{fill, text};
use super::ui::rect;
use super::*;
use crate::messages::clock;
use crate::stats::Record;
use dispatch2::DispatchQueue;
use objc2::sel;
use std::io;
use storage::Archive;

const BARS: u64 = crate::stats::HISTORY_SECONDS;
const ROWS: usize = 9;
const FILES: usize = 12;

// 버튼 순서는 command:에서 사용하는 액션 태그와 일치해야 함
fn history_buttons() -> [(&'static str, i32, i32, i32); 16] {
    let strings = tr();
    [
        (strings.history.up, 14, 477, 82),
        (strings.history.down, 98, 477, 82),
        (strings.history.previous, 220, 72, 80),
        (strings.history.next, 300, 72, 80),
        (strings.history.up, 734, 324, 45),
        (strings.history.down, 779, 324, 45),
        (strings.history.current, 12, 14, 175),
        (strings.history.all_seconds, 388, 72, 115),
        (strings.history.peak, 507, 72, 70),
        (strings.history.end, 464, 14, 120),
        (strings.history.start, 584, 14, 110),
        (strings.history.reset, 694, 14, 90),
        (strings.history.delete_selected, 12, 524, 175),
        (strings.history.delete_all, 12, 556, 175),
        (strings.history.keyboard, 220, 42, 100),
        (strings.common.mouse, 320, 42, 82),
    ]
}

fn date(ms: u64) -> String {
    let f = NSDateFormatter::new();
    f.setDateFormat(Some(&NSString::from_str(tr().history.date_format)));
    f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.))
        .to_string()
}
#[derive(Default)]
struct Page {
    mouse: bool,
    files: Vec<Archive>,
    dates: Vec<String>,
    first: usize,
    archive: Option<(Archive, Record)>,
    older: Option<(storage::Window, Option<Record>)>,
    offset: Option<u64>,
    selected: Option<(u64, u64)>,
    row: usize,
    notice: String,
    hover: Option<u64>,
}
impl Page {
    fn reset(&mut self) {
        self.older = None;
        self.hover = None;
        self.selected = None;
        self.notice.clear();
        self.offset = None;
        self.row = 0;
    }
    fn span(&self, elapsed: Duration) -> (u64, u64) {
        let end = elapsed.as_secs() + 1;
        (self.offset.unwrap_or_else(|| end.saturating_sub(BARS)), end)
    }
    fn select(&mut self, sec: u64, extend: bool) {
        let anchor = if extend {
            self.selected.map_or(sec, |s| s.0)
        } else {
            sec
        };
        self.selected = Some((anchor, sec));
        self.row = 0;
    }
}
#[derive(Default)]
pub(super) struct History {
    window: OnceCell<Retained<NSWindow>>,
    page: RefCell<Page>,
    pub(super) busy: Cell<bool>,
    ticking: Cell<bool>,
    input_pending: Cell<bool>,
    save_pending: Cell<bool>,
    saving: Cell<bool>,
    quit_after_save: Cell<bool>,
    saved_count: Cell<u64>,
}
impl History {
    fn refresh(&self) {
        if let Some(w) = self.window.get()
            && w.isVisible()
        {
            w.contentView().unwrap().setNeedsDisplay(true);
        }
    }
    pub(super) fn refresh_live(&self) {
        if self.window.get().is_some() && self.page.borrow().archive.is_none() {
            self.refresh()
        }
    }
    pub(super) fn input_changed(&self) {
        if self.input_pending.get()
            || !self.window.get().is_some_and(|w| w.isVisible())
            || self.page.borrow().archive.is_some()
        {
            return;
        }
        self.input_pending.set(true);
        let block = RcBlock::new(|_: NonNull<NSTimer>| {
            with_view(|v| {
                v.history.input_pending.set(false);
                v.history.refresh_live();
            })
        });
        // 통계 창의 연속 입력만 50ms 단위로 병합. 오버레이와 직접 조작은 즉시 갱신
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.05, false, &block);
        }
    }
    fn tick(&self, elapsed: Duration) {
        if self.ticking.replace(true) {
            return;
        }
        let block = RcBlock::new(|_: NonNull<NSTimer>| {
            with_view(|v| {
                v.history.ticking.set(false);
                v.history.refresh_live();
            })
        });
        // 통계 창에서 현재 세션을 표시하는 동안 다음 초 경계에만 갱신
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                1. - elapsed.subsec_nanos() as f64 / 1e9,
                false,
                &block,
            );
        }
    }
}
define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Chart;
    impl Chart{
        #[unsafe(method(isFlipped))]
        fn flipped(&self)->bool{true}
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts(&self)->bool{true}
        #[unsafe(method(drawRect:))]
        fn draw(&self,_:NSRect){with_view(Viewer::draw_history)}
        #[unsafe(method(command:))]
        fn command(&self,b:&NSButton){with_view(|v|v.command(b.tag()))}
        #[unsafe(method(mouseMoved:))]
        fn moved(&self,e:&NSEvent){
            let point=self.convertPoint_fromView(e.locationInWindow(),None);
            with_view(|v|{
                let mut p=v.history.page.borrow_mut();
                let hover=if (222.0..822.0).contains(&point.x)&&(110.0..272.0).contains(&point.y){
                    Some((point.x as u64-222)/10)
                }else{None};
                if p.hover!=hover{p.hover=hover;drop(p);v.history.refresh()}
            })
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self,e:&NSEvent){self.pick(e,false)}
        #[unsafe(method(mouseDragged:))]
        fn drag(&self,e:&NSEvent){self.pick(e,true)}
        #[unsafe(method(keyDown:))]
        fn key(&self,e:&NSEvent){
            if matches!(e.keyCode(),123|124){
                with_view(|v|v.arrow(e.keyCode()==124,e.modifierFlags().bits()&(1<<17)!=0))
            }
        }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self,e:&NSEvent){
            let p=self.convertPoint_fromView(e.locationInWindow(),None);
            let delta=if e.scrollingDeltaX()!=0.{e.scrollingDeltaX()}else{e.scrollingDeltaY()};
            if delta!=0.{
                let tag=if p.x<210.{0}else if p.y<300.{2}else{4};
                with_view(|v|v.command(tag+isize::from(delta<0.)))
            }
        }
    }
);
impl Chart {
    fn pick(&self, e: &NSEvent, drag: bool) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        with_view(|v| {
            if p.x < 210. && p.y >= 84. && !drag {
                let page = v.history.page.borrow();
                let row = (p.y as usize - 84) / 32;
                if row < FILES
                    && let Some(path) = page.files.get(page.first + row).cloned()
                {
                    drop(page);
                    v.load_record(path);
                }
            } else if (222.0..822.0).contains(&p.x) && (110.0..272.0).contains(&p.y) {
                let mut page = v.history.page.borrow_mut();
                let (first, end) = page.span(v.elapsed(&page));
                let sec = first + (p.x as u64 - 222) / 10;
                if sec < end {
                    page.offset = Some(first);
                    page.select(sec, drag);
                }
                drop(page);
                v.history.refresh();
            }
        })
    }
}
fn make_window(mtm: MainThreadMarker) -> Retained<NSWindow> {
    let frame = rect(0, 0, 844, 634);
    // 차트는 NSView의 초기화 계약을 따르며 창 수명은 Rust에서 관리
    let (w, chart): (Retained<NSWindow>, Retained<Chart>) = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            false,
        );
        w.setReleasedWhenClosed(false);
        (w, objc2::msg_send![Chart::alloc(mtm),initWithFrame:frame])
    };
    w.setTitle(&NSString::from_str(tr().common.history));
    w.setContentView(Some(&chart));
    for (i, (title, x, y, width)) in history_buttons().into_iter().enumerate() {
        // command: 액션은 이 차트의 버튼에서만 수신
        let b = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&chart),
                Some(sel!(command:)),
                mtm,
            )
        };
        b.setFrame(rect(x, y, width, 30));
        b.setTag(i as _);
        chart.addSubview(&b);
    }
    w.setAcceptsMouseMovedEvents(true);
    w.center();
    w.makeFirstResponder(Some(&chart));
    w
}
impl Viewer {
    fn dir(&self) -> PathBuf {
        self.path.with_file_name("sessions")
    }
    pub(super) fn schedule_checkpoint(&self, delay: f64) {
        if self.path.as_os_str().is_empty() || self.history.save_pending.replace(true) {
            return;
        }
        let block = RcBlock::new(|_: NonNull<NSTimer>| {
            with_view(|v| {
                v.history.save_pending.set(false);
                v.checkpoint();
            })
        });
        // 입력이 있는 구간에서만 일회성 타이머 예약
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(delay, false, &block);
        }
    }
    fn checkpoint(&self) {
        if self.history.busy.get() {
            self.schedule_checkpoint(1.);
            return;
        }
        let s = self.state.borrow();
        let count = s.session.record.total();
        if s.session.stopped || count == 0 || count == self.history.saved_count.get() {
            return;
        }
        let mut snapshot = s.session.record.clone();
        snapshot.elapsed = s.session.elapsed(self.start.elapsed());
        let second = snapshot.elapsed.as_secs();
        drop(s);
        let dir = self.dir();
        self.history.saving.set(true);
        self.job(
            move || storage::save(&dir, &snapshot),
            move |v, result| {
                v.history.saving.set(false);
                match result {
                    Ok(_) => {
                        v.state.borrow_mut().session.record.checkpointed(second);
                        v.history.saved_count.set(count);
                    }
                    Err(e) => {
                        log::error!("History checkpoint failed: {e}");
                        v.schedule_checkpoint(60.);
                    }
                }
                if v.history.quit_after_save.replace(false) {
                    let app = NSApplication::sharedApplication(v.window.mtm());
                    let reply = if v.prepare_quit() {
                        v.finish(true)
                    } else {
                        NSApplicationTerminateReply::TerminateCancel
                    };
                    if reply != NSApplicationTerminateReply::TerminateLater {
                        app.replyToApplicationShouldTerminate(
                            reply == NSApplicationTerminateReply::TerminateNow,
                        );
                    }
                }
            },
        )
    }
    pub(super) fn defer_quit(&self) -> bool {
        if self.history.saving.get() {
            self.history.quit_after_save.set(true);
            true
        } else {
            false
        }
    }
    pub(super) fn show_history(&self) {
        log::info!("History window opened");
        let mtm = self.window.mtm();
        let w = self.history.window.get_or_init(|| make_window(mtm));
        NSApplication::sharedApplication(mtm).activate();
        w.makeKeyAndOrderFront(None);
        if !self.history.busy.get() {
            let mut page = self.history.page.borrow_mut();
            page.archive = None;
            page.reset();
        }
        self.history.refresh();
        self.reload()
    }
    fn elapsed(&self, p: &Page) -> Duration {
        p.archive.as_ref().map_or_else(
            || self.state.borrow().session.elapsed(self.start.elapsed()),
            |a| a.1.elapsed,
        )
    }
    fn arrow(&self, right: bool, extend: bool) {
        let mut p = self.history.page.borrow_mut();
        let (first, end) = p.span(self.elapsed(&p));
        let next = p.selected.map_or(first, |(_, s)| {
            if right {
                (s + 1).min(end - 1)
            } else {
                s.saturating_sub(1)
            }
        });
        p.offset = Some(first.clamp(next.saturating_sub(BARS - 1), next));
        p.select(next, extend);
        drop(p);
        self.history.refresh()
    }
    pub(super) fn job<T: Send + 'static>(
        &self,
        task: impl FnOnce() -> io::Result<T> + Send + 'static,
        done: impl FnOnce(&Viewer, io::Result<T>) + Send + 'static,
    ) {
        if self.history.busy.replace(true) {
            return;
        }
        self.history.page.borrow_mut().notice = tr().history.working.into();
        self.history.refresh();
        std::thread::spawn(move || {
            let result = task();
            DispatchQueue::main().exec_async(move || {
                with_view(|v| {
                    v.history.busy.set(false);
                    v.history.page.borrow_mut().notice = result
                        .as_ref()
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_default();
                    done(v, result);
                    v.history.refresh()
                })
            })
        });
    }
    pub(super) fn reload(&self) {
        let dir = self.dir();
        self.job(
            move || {
                storage::list(&dir).inspect_err(|e| log::error!("Failed to list sessions: {e}"))
            },
            |v, files| {
                if let Ok(mut files) = files {
                    let s = v.state.borrow();
                    if s.session.record.saved.is_some() {
                        let active = Archive::current(&v.dir(), &s.session.record);
                        files.retain(|file| file != &active);
                    }
                    let mut p = v.history.page.borrow_mut();
                    p.dates = files.iter().map(|f| date(f.started_ms())).collect();
                    p.files = files;
                    p.first = p.first.min(p.files.len().saturating_sub(FILES));
                }
            },
        )
    }
    fn load_record(&self, path: Archive) {
        self.job(
            move || {
                storage::read(&path)
                    .inspect_err(|e| log::error!("Failed to load session: {e}"))
                    .map(|r| (path, r))
            },
            |v, result| {
                if let Ok(data) = result {
                    let mut p = v.history.page.borrow_mut();
                    p.archive = Some(data);
                    p.reset();
                }
            },
        )
    }
    pub(super) fn confirm(&self, message: &str) -> bool {
        let alert = NSAlert::new(self.window.mtm());
        alert.setMessageText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str(tr().common.cancel));
        alert.addButtonWithTitle(&NSString::from_str(tr().common.confirm));
        alert.runModal() == 1001
    }
    fn delete(&self, all: bool) {
        let p = self.history.page.borrow();
        let files = if all {
            p.files.clone()
        } else {
            p.archive.iter().map(|a| a.0.clone()).collect()
        };
        drop(p);
        if files.is_empty() || !self.confirm(&tr().history.confirm_delete(files.len())) {
            return;
        }
        self.job(
            move || {
                storage::delete(&files)
                    .inspect_err(|e| log::error!("Failed to delete session history: {e}"))
            },
            |v, result| {
                if result.is_ok() {
                    let mut p = v.history.page.borrow_mut();
                    p.archive = None;
                    p.reset();
                    drop(p);
                    v.reload()
                }
            },
        )
    }
    pub(super) fn restart(&self) {
        log::info!("New session started");
        let mut s = self.state.borrow_mut();
        self.history.saved_count.set(0);
        s.session = Session::default();
        s.kps = Kps::default();
        s.cps = Kps::default();
        s.resume(self.start.elapsed());
        drop(s);
        let mut p = self.history.page.borrow_mut();
        p.archive = None;
        p.reset();
        drop(p);
        self.redraw()
    }
    fn command(&self, tag: isize) {
        if self.history.busy.get() {
            return;
        }
        let mut p = self.history.page.borrow_mut();
        p.notice.clear();
        let elapsed = self.elapsed(&p);
        let (first, end) = p.span(elapsed);
        match tag {
            0 => p.first = p.first.saturating_sub(FILES),
            1 => p.first = (p.first + FILES).min(p.files.len().saturating_sub(FILES)),
            2 => p.offset = Some(first.saturating_sub(BARS)),
            3 => p.offset = Some((first + BARS).min(end.saturating_sub(BARS))),
            4 => p.row = p.row.saturating_sub(ROWS),
            5 => {
                let s = self.state.borrow();
                let r = p.archive.as_ref().map_or(&s.session.record, |a| &a.1);
                if p.row + ROWS < r.counts(p.mouse).frequency(0, end).len() {
                    p.row += ROWS
                }
            }
            6 => {
                p.archive = None;
                p.reset()
            }
            7 => p.reset(),
            8 => {
                let s = self.state.borrow();
                let r = p.archive.as_ref().map_or(&s.session.record, |a| &a.1);
                if let Some((sec, _)) = r.counts(p.mouse).peak(elapsed) {
                    p.select(sec, false);
                    p.offset = Some(sec.saturating_sub(30))
                }
            }
            9 | 11 if p.archive.is_some() => p.notice = tr().history.select_current.into(),
            9 => {
                drop(p);
                self.finish(false);
            }
            10 => {
                drop(p);
                let stopped = self.state.borrow().session.stopped;
                if stopped {
                    self.restart()
                } else {
                    self.history.page.borrow_mut().notice = tr().history.end_first.into()
                }
            }
            11 => {
                drop(p);
                if self.confirm(tr().history.confirm_reset) {
                    let s = self.state.borrow();
                    let checkpoint = s
                        .session
                        .record
                        .saved
                        .map(|_| Archive::current(&self.dir(), &s.session.record));
                    drop(s);
                    if let Some(file) = checkpoint {
                        self.job(
                            move || {
                                storage::delete(&[file]).inspect_err(|e| {
                                    log::error!("Failed to delete session history: {e}")
                                })
                            },
                            |v, result| {
                                if result.is_ok() {
                                    v.restart()
                                }
                            },
                        )
                    } else {
                        self.restart()
                    }
                }
            }
            14 | 15 => {
                p.mouse = tag == 15;
                p.row = 0;
            }
            12 | 13 => {
                drop(p);
                self.delete(tag == 13)
            }
            _ => (),
        }
        self.history.refresh()
    }
    pub(super) fn finish(&self, quit: bool) -> NSApplicationTerminateReply {
        use NSApplicationTerminateReply as Reply;
        if self.history.busy.get() {
            return Reply::TerminateCancel;
        }
        let mut s = self.state.borrow_mut();
        if s.session.stopped {
            return Reply::TerminateNow;
        }
        s.session.pause(self.start.elapsed());
        s.session.stopped = true;
        s.kps = Kps::default();
        s.cps = Kps::default();
        self.redraw();
        if s.session.record.total() == 0 {
            log::info!("Empty session ended (quit={quit})");
            return Reply::TerminateNow;
        }
        let dir = self.dir();
        let record = std::mem::take(&mut s.session.record);
        drop(s);
        // 저장 실패 시 같은 세션으로 복귀하기 위해 원본을 작업 결과와 함께 반환
        self.job(
            move || {
                let saved = storage::save(&dir, &record);
                Ok((record, saved))
            },
            move |v, result| {
                let (record, saved) = result.unwrap();
                let ok = saved.is_ok();
                if ok {
                    log::info!("Session ended (quit={quit})");
                }
                match saved {
                    Ok(path) if !quit => {
                        let mut p = v.history.page.borrow_mut();
                        p.archive = Some((path, record));
                        p.reset();
                        p.first = 0;
                        drop(p);
                        v.reload();
                    }
                    Ok(_) => (),
                    Err(err) => {
                        log::error!("Failed to save session: {err}");
                        let mut s = v.state.borrow_mut();
                        s.session.record = record;
                        s.session.stopped = false;
                        s.resume(v.start.elapsed());
                        drop(s);
                        v.redraw();
                        let alert = NSAlert::new(v.window.mtm());
                        alert.setMessageText(&NSString::from_str(tr().history.save_failed));
                        alert.setInformativeText(&NSString::from_str(&err.to_string()));
                        alert.runModal();
                    }
                }
                if quit {
                    NSApplication::sharedApplication(v.window.mtm())
                        .replyToApplicationShouldTerminate(ok)
                }
            },
        );
        Reply::TerminateLater
    }
    fn draw_history(&self) {
        let p = self.history.page.borrow();
        let elapsed = self.elapsed(&p);
        let s = self.state.borrow();
        let live = p.archive.is_none();
        let r = p.archive.as_ref().map_or(&s.session.record, |a| &a.1);
        let status = if !live {
            tr().history.saved
        } else if s.session.stopped {
            tr().history.stopped
        } else if !s.monitoring || s.editor.is_some() {
            tr().history.paused
        } else {
            self.history.tick(elapsed);
            tr().history.live
        };
        let fg = NSColor::labelColor();
        let blue = NSColor::systemBlueColor();
        let soft = NSColor::controlBackgroundColor();
        let label = |value: &str, x, y, w| text(value, rect(x, y, w, 24), 13., &fg);
        label(&tr().history.saved_sessions(p.files.len()), 8, 52, 188);
        if p.files.is_empty() {
            label(tr().history.empty, 8, 90, 188)
        }
        for (i, d) in p.dates.iter().skip(p.first).take(FILES).enumerate() {
            let a = rect(10, 84 + i as i32 * 32, 182, 30);
            if p.archive
                .as_ref()
                .is_some_and(|(file, _)| file == &p.files[p.first + i])
            {
                fill(a, &blue, 6.);
                text(d, a, 13., &NSColor::whiteColor())
            } else {
                text(d, a, 13., &fg)
            }
        }
        label(
            &format!(
                "{}  ·  {}  ·  {}",
                r.preset,
                status,
                clock(elapsed.as_secs())
            ),
            215,
            16,
            240,
        );
        let from = r.retained_from();
        let (first, end) = p.span(elapsed);
        let (start, stop) = p
            .selected
            .map_or((0, end), |(a, b)| (a.min(b), a.max(b) + 1));
        let older = if first < from || (start > 0 && start < from) || stop < from {
            let request = storage::Window {
                file: p
                    .archive
                    .as_ref()
                    .map_or_else(|| Archive::current(&self.dir(), r), |a| a.0.clone()),
                first,
                selected: p.selected.map(|_| (start, stop)),
                from,
            };
            if let Some((_, cached)) = p.older.as_ref().filter(|(key, _)| *key == request) {
                let Some(old) = cached else {
                    label(tr().history.read_failed, 220, 110, 600);
                    return;
                };
                Some(old.counts(p.mouse))
            } else {
                label(tr().history.loading, 220, 110, 600);
                drop(p);
                drop(s);
                if !self.history.busy.get() {
                    let query = request.clone();
                    self.job(
                        move || {
                            storage::read_window(&query.file, Some(&query))
                                .inspect_err(|e| log::error!("Failed to read history range: {e}"))
                        },
                        move |v, result| {
                            v.history.page.borrow_mut().older = Some((request, result.ok()));
                        },
                    );
                }
                return;
            }
        } else {
            None
        };
        let r = r.counts(p.mouse);
        label(
            &tr().history.summary(p.mouse, r.total(), r.peak(elapsed)),
            406,
            44,
            410,
        );
        let at = |sec| {
            if sec < from {
                older.map_or(0, |old| old.at(sec))
            } else {
                r.at(sec)
            }
        };
        let last = end.min(first + BARS);
        let max = (first..last).map(at).max().unwrap_or(0).max(1);
        let detail = match p.hover.map(|index| first + index) {
            Some(sec) if sec < last => tr().history.detail(p.mouse, sec, at(sec)),
            _ => tr().history.scale(max),
        };
        label(&detail, 610, 74, 206);
        fill(rect(220, 110, 604, 162), &soft, 6.);
        for sec in first..last {
            let x = 222 + 10 * (sec - first) as i32;
            let h = (150. * at(sec) as f64 / max as f64) as i32;
            let chosen = p.selected.is_some() && (start..stop).contains(&sec);
            if chosen {
                fill(rect(x, 110, 10, 162), &NSColor::selectedControlColor(), 1.)
            }
            if h > 0 {
                fill(rect(x + 1, 269 - h, 8, h), &blue, 2.)
            }
            if sec == elapsed.as_secs() {
                fill(rect(x, 268, 10, 3), &NSColor::systemOrangeColor(), 1.)
            }
            if (sec - first).is_multiple_of(10) {
                label(&clock(sec), x - 10, 276, 64)
            }
        }
        let rows = r.frequency_with(start, stop, from, older);
        let total = rows.iter().map(|x| x.1).sum::<u64>();
        label(
            &tr().history.selection(
                p.mouse,
                p.selected.map(|_| (start, stop)),
                total,
                rows.len(),
            ),
            222,
            326,
            480,
        );
        for (i, &(code, n)) in rows.iter().skip(p.row).take(ROWS).enumerate() {
            let y = 354 + i as i32 * 27;
            let ratio = n as f64 / total.max(1) as f64;
            label(labels::name(code), 220, y, 80);
            fill(rect(310, y + 6, 334, 12), &soft, 5.);
            if n > 0 {
                fill(
                    rect(310, y + 6, (334. * ratio).ceil() as i32, 12),
                    &blue,
                    5.,
                )
            }
            label(&n.to_string(), 646, y, 96);
            label(&format!("{:.1}%", ratio * 100.), 738, y, 84);
        }
        let hint = if p.notice.is_empty() {
            tr().history.hint
        } else {
            &p.notice
        };
        label(hint, 10, 600, 824)
    }
}

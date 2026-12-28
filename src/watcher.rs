use eframe::egui;
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// 事件防抖窗口：合并批量复制/改名产生的连续事件
const DEBOUNCE: Duration = Duration::from_millis(250);
/// 程序自身执行改名/撤销期间屏蔽事件的时间窗
const SELF_SUPPRESS: Duration = Duration::from_millis(500);

pub enum DirPoll {
    Idle,
    Changed,
    Lost,
}

pub struct DirWatcher {
    ctx: egui::Context,
    watcher: Option<RecommendedWatcher>,
    watched: Option<PathBuf>,
    rx: Receiver<notify::Result<Event>>,
    pending: bool,
    first_event: Instant,
    suppress_until: Instant,
    lost: bool,
}

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

/// 只关心会改变文件名集合的事件；内容写入/属性变化/访问不触发重扫
fn is_name_change(kind: &EventKind) -> bool {
    match kind {
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Any => true,
        EventKind::Modify(ModifyKind::Name(_)) => true,
        _ => false,
    }
}

impl DirWatcher {
    pub fn new(ctx: egui::Context) -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            ctx,
            watcher: None,
            watched: None,
            rx,
            pending: false,
            first_event: Instant::now(),
            suppress_until: Instant::now(),
            lost: false,
        }
    }

    /// 确保监听指定目录；目录未变时复用现有监听器
    pub fn ensure(&mut self, dir: &Path) -> bool {
        if self.watcher.is_some() && self.watched.as_deref().map(norm) == Some(norm(dir)) {
            return true;
        }
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = &res {
                if !is_name_change(&ev.kind) {
                    return;
                }
            }
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        let Ok(mut w) = watcher else {
            self.stop();
            return false;
        };
        if w.watch(dir, RecursiveMode::NonRecursive).is_err() {
            self.stop();
            return false;
        }
        self.watcher = Some(w);
        self.watched = Some(dir.to_path_buf());
        self.rx = rx;
        self.pending = false;
        true
    }

    pub fn stop(&mut self) {
        self.watcher = None;
        self.watched = None;
        self.pending = false;
        self.lost = false;
        while self.rx.try_recv().is_ok() {}
    }

    /// 屏蔽程序自身改名/撤销产生的事件
    pub fn suppress(&mut self) {
        self.suppress_until = Instant::now() + SELF_SUPPRESS;
        self.pending = false;
        while self.rx.try_recv().is_ok() {}
    }

    pub fn poll(&mut self) -> DirPoll {
        if self.watcher.is_none() {
            return DirPoll::Idle;
        }
        let now = Instant::now();
        while let Ok(res) = self.rx.try_recv() {
            match res {
                Ok(ev) => {
                    if now < self.suppress_until || !is_name_change(&ev.kind) {
                        continue;
                    }
                    if !self.pending {
                        self.pending = true;
                        self.first_event = now;
                    }
                }
                Err(_) => self.lost = true,
            }
        }
        if self.lost {
            self.lost = false;
            self.stop();
            return DirPoll::Lost;
        }
        if self.pending {
            let elapsed = self.first_event.elapsed();
            if elapsed >= DEBOUNCE {
                self.pending = false;
                return DirPoll::Changed;
            }
            // 防抖窗口尚未结束：预约到期后的重绘，确保空闲状态下也能自动刷新
            self.ctx.request_repaint_after(DEBOUNCE - elapsed);
        }
        DirPoll::Idle
    }
}

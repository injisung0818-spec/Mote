#[path = "ui_test.rs"]
mod ui_test;
use crate::{decoder::FULL, player::Player};
use crate::{
    diagnostics::{Stats, epoch},
    render::{Frame, Source},
};
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::atomic::Ordering, time::Instant};

fn output_format() -> u32 {
    if std::env::var_os("MOTE_VIDEO_RANGE").is_some()
        && std::env::var("MOTE_RENDERER").as_deref() != Ok("gpui")
    {
        crate::decoder::VIDEO
    } else {
        FULL
    }
}

pub fn run() {
    gpui_platform::application().run(|cx| {
        let bounds = Bounds::centered(None, size(px(1024.), px(672.)), cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(860.), px(360.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Mote".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Viewer::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

const MODES: [(usize, usize); 4] = [(1920, 30), (1920, 60), (2560, 30), (2560, 60)];
const TOP: f32 = 56.;
const PANEL: f32 = 48.;
const FOOT: f32 = 40.;
fn normalize(w: f32, h: f32, x: f32, y: f32, aspect: f32, bottom: f32) -> Option<(f32, f32)> {
    let available = h - TOP - bottom;
    if available <= 0. || w <= 0. {
        return None;
    }
    let width = w.min(available * aspect);
    let height = width / aspect;
    let u = (x - (w - width) * 0.5) / width;
    let v = (y - TOP - (available - height) * 0.5) / height;
    let inside = |a: f32| (-f32::EPSILON..=1. + f32::EPSILON).contains(&a);
    (inside(u) && inside(v)).then_some((u.clamp(0., 1.), v.clamp(0., 1.)))
}

#[derive(Default)]
struct Input {
    pointer: Option<(f32, f32)>,
    selected: bool,
    keys: std::collections::HashSet<String>,
    buttons: Vec<MouseButton>,
    modifiers: Modifiers,
    entries: usize,
    exits: usize,
    drags: usize,
}
impl Input {
    fn update(&mut self, pos: Option<(f32, f32)>) {
        match (self.pointer, pos) {
            (Some(_), None) => {
                self.exits += 1;
                self.buttons.clear()
            }
            (None, Some(_)) => self.entries += 1,
            _ => {}
        }
        self.pointer = pos;
    }
    fn reset(&mut self) {
        self.update(None);
        self.selected = false;
        self.keys.clear();
        self.buttons.clear();
        self.modifiers = Modifiers::default();
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Control {
    Open,
    Pattern,
    Playback,
    Repeat,
    Resolution(usize),
    Rate(usize),
    Details,
}
struct Viewer {
    integrated: bool,
    pattern: bool,
    failure: Option<&'static str>,
    last_layout: Option<(Size<Pixels>, f32, bool)>,
    surface: Option<crate::metal::Metal>,
    path: Option<PathBuf>,
    repeat: bool,
    generation: u64,
    player: Option<crate::player::Player>,
    focus: FocusHandle,
    mode: usize,
    image: bool,
    source: Source,
    stats: Stats,
    bench: bool,
    warm: bool,
    details: bool,
    events: [usize; 7],
    input: Input,
}
impl Viewer {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        if std::env::var_os("MOTE_UI_TEST").is_some() {
            ui_test::schedule(window, cx)
        }
        window.focus(&focus, cx);
        cx.observe_window_activation(window, |this, _, _| {
            this.events[6] += 1;
            this.input.reset()
        })
        .detach();
        let image = std::env::var_os("MOTE_IMAGE").is_some();
        let bench = std::env::var_os("MOTE_BENCH").is_some();
        let player = std::env::var_os("MOTE_H264").map(|path| {
            crate::player::Player::new(
                path.into(),
                if std::env::var("MOTE_FPS").as_deref() == Ok("30") {
                    30
                } else {
                    60
                },
                output_format(),
                std::env::var("MOTE_SECONDS")
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|v| *v <= 86400),
                true,
            )
        });
        // 화면 잠금으로 표시 콜백이 중단되어도 시간 제한이 있는 검사는 종료한다.
        if let Some(seconds) = player.as_ref().and_then(|p| p.seconds) {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(seconds + 8))
                    .await;
                let _ = this.update_in(cx, |this, _, _| {
                    if let Some(p) = this.player.as_mut() {
                        eprintln!("표시 갱신 중단 또는 시간 초과 · 측정 제외");
                        p.report();
                    }
                    // NSApp의 일반 종료가 자동 측정 실패를 성공 코드로 바꾸기 전에 세션을 정리한다.
                    this.player = None;
                    std::process::exit(1);
                });
            })
            .detach()
        }
        let path = player.as_ref().map(|p| p.path.clone());
        let mode = usize::from(player.as_ref().is_some_and(|p| p.fps == 60));
        Self {
            integrated: std::env::var("MOTE_RENDERER").as_deref() != Ok("gpui"),
            pattern: bench || image || std::env::var_os("MOTE_PATTERN").is_some(),
            failure: None,
            last_layout: None,
            surface: None,
            path,
            repeat: player.is_some(),
            generation: 0,
            player,
            focus,
            mode,
            image,
            source: Source::new(1920, image).expect("Core Video 풀 생성 실패"),
            stats: Stats::new(),
            bench,
            warm: bench,
            details: false,
            events: [0; 7],
            input: Input::default(),
        }
    }
    fn select(&mut self, mode: usize, window: &mut Window) {
        let source = Source::new(MODES[mode].0, self.image).expect("Core Video 풀 생성 실패");
        self.source.clear(window);
        self.source = source;
        self.mode = mode;
        self.stats = Stats::new();
        self.warm = self.bench;
    }
    fn update_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (width, fps) = MODES[self.mode];
        if self.bench && self.warm && self.stats.elapsed() >= 5. {
            self.warm = false;
            self.stats = Stats::new();
            println!(
                "START {:.3} {width}/{fps} {:?}",
                epoch(),
                window.viewport_size()
            );
        } else if self.bench && !self.warm && self.stats.elapsed() >= 31. {
            self.stats.report(width, fps, self.image);
            if self.mode == 3 {
                cx.quit();
                return;
            }
            self.select(self.mode + 1, window);
            return;
        }
        let s = &mut self.stats;
        let slot = (s.elapsed() * fps as f64) as usize;
        if slot < s.slots {
            return;
        }
        s.slots = slot + 1;
        let start = Instant::now();
        if let Err(status) = self.source.generate(slot, window) {
            s.failures += 1;
            if s.failures == 1 {
                eprintln!("프레임 오류 {status}")
            }
            return;
        }
        s.generated += 1;
        let duration = start.elapsed().as_secs_f64() * 1000.;
        s.total += duration;
        if self.bench && !self.warm {
            s.samples.push(duration)
        }
        let id = s.start;
        cx.on_next_frame(window, move |this, _, _| {
            if this.stats.start == id {
                this.stats.callbacks += 1
            }
        });
        s.submitted += 1;
    }

    fn stop(&mut self, window: &mut Window) {
        self.input.reset();
        self.surface = None;
        self.failure = None;
        self.last_layout = None;
        self.generation += 1;
        if let Some(player) = self.player.take() {
            player.retire()
        }
        self.source.clear(window);
    }
    fn restart(&mut self, window: &mut Window) {
        self.stop(window);
        if let Some(path) = &self.path {
            self.player = Some(Player::new(
                path.clone(),
                MODES[self.mode].1 as i32,
                output_format(),
                None,
                self.repeat,
            ));
        }
    }
    fn control(&mut self, action: Control, window: &mut Window, cx: &mut Context<Self>) {
        self.input.reset();
        if action == Control::Details {
            self.details = !self.details;
            return;
        }
        if self.bench || self.player.as_ref().is_some_and(|v| v.seconds.is_some()) {
            return;
        }
        match action {
            Control::Open => {
                let result = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("H.264 파일 열기".into()),
                });
                cx.spawn_in(window, async move |this, cx| {
                    if let Ok(Ok(Some(mut files))) = result.await
                        && let Some(path) = files.pop()
                    {
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.path = Some(path);
                            this.restart(window);
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
            Control::Pattern => {
                self.pattern = true;
                self.path = None;
                self.restart(window);
                self.select(self.mode, window)
            }
            Control::Playback => {
                if self.player.as_ref().is_some_and(|p| !p.finished()) {
                    self.stop(window);
                } else {
                    self.restart(window)
                }
            }
            Control::Repeat => {
                self.repeat = !self.repeat;
                if let Some(p) = &self.player {
                    p.repeat.store(self.repeat, Ordering::Release)
                }
            }
            Control::Rate(index) => {
                let mode = self.mode / 2 * 2 + index;
                if self.path.is_some() {
                    self.mode = mode;
                    if self.player.is_some() {
                        self.restart(window)
                    }
                } else {
                    self.select(mode, window)
                }
            }
            Control::Resolution(index) => self.select(index * 2 + self.mode % 2, window),
            Control::Details => {}
        }
    }

    fn locate(&mut self, pos: Point<Pixels>, window: &Window) -> bool {
        use objc2_core_video::{CVPixelBufferGetHeight, CVPixelBufferGetWidth};
        let size = window.viewport_size();
        let point = self.source.frame.as_ref().and_then(|frame| {
            let aspect = match frame {
                Frame::Video(pixel) => {
                    CVPixelBufferGetWidth(pixel) as f32 / CVPixelBufferGetHeight(pixel) as f32
                }
                Frame::Image(_) => 16. / 9.,
            };
            normalize(
                size.width.into(),
                size.height.into(),
                pos.x.into(),
                pos.y.into(),
                aspect,
                self.bottom(),
            )
        });
        self.input.update(point);
        point.is_some()
    }
    fn bottom(&self) -> f32 {
        FOOT + if self.details { PANEL } else { 0. }
    }

    fn drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.generation;
        if let Some(wake) = self.player.as_mut().and_then(|p| p.wake.take()) {
            cx.spawn_in(window, async move |this, cx| {
                while wake.recv().await.is_ok() {
                    if !matches!(
                        this.update_in(cx, |v, w, cx| {
                            if v.generation != generation || v.player.is_none() {
                                return false;
                            }
                            v.present(w, cx);
                            if v.player.as_ref().is_some_and(Player::finished) {
                                cx.notify()
                            }
                            true
                        }),
                        Ok(true)
                    ) {
                        break;
                    }
                }
            })
            .detach();
        }
        // 가시성 복원과 레이아웃 변경은 새 디코딩 알림 없이도 처리한다.
        self.present(window, cx);
    }

    fn present(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(reason) = self.draw_frame(window, cx) {
            let timed = self.player.as_ref().is_some_and(|p| p.seconds.is_some());
            self.stop(window);
            self.failure = Some(reason);
            eprintln!("재생 오류 · {reason}");
            cx.notify();
            if timed {
                std::process::exit(1)
            }
        }
    }

    fn draw_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> crate::annex::Result<()> {
        let bottom = self.bottom();
        let Some(p) = self.player.as_mut() else {
            return Ok(());
        };
        if let Some(e) = p.error() {
            return Err(e);
        }
        let started = Instant::now();
        let layout = (window.viewport_size(), window.scale_factor(), self.details);
        let visible = match self.surface.as_mut() {
            Some(m) => m.layout(window, TOP, bottom)?,
            None => crate::metal::visible(),
        };
        if visible {
            if let Some(frame) = p.take() {
                if self.surface.is_none() {
                    let mut m = crate::metal::Metal::new(false)?;
                    if !m.layout(window, TOP, bottom)? {
                        return Ok(());
                    }
                    self.surface = Some(m);
                }
                let m = self.surface.as_mut().unwrap();
                m.submit(&frame.buffer, false, frame.index)?;
                let measured = p.submit(&frame, started);
                m.wait(None)?;
                if measured {
                    p.callbacks += 1
                }
                let first = self.source.frame.is_none();
                self.source.frame = Some(Frame::Video(frame.buffer.0));
                self.last_layout = Some(layout);
                if first || frame.index % 15 == 0 {
                    cx.notify()
                }
            } else if self.last_layout != Some(layout)
                && let Some(Frame::Video(last)) = &self.source.frame
                && let Some(m) = self.surface.as_mut()
            {
                m.submit(&crate::decoder::Buffer(last.clone()), false, -1)?;
                m.wait(None)?;
                self.last_layout = Some(layout);
            }
        } else if p.seconds.is_some() {
            p.finish_hidden();
        }
        if p.finished() && p.seconds.is_some() {
            p.report();
            if !p.successful() || p.callbacks == 0 {
                return Err("측정 실패");
            }
            self.player = None;
            cx.quit();
        }
        Ok(())
    }
    fn button(
        &self,
        label: &'static str,
        selected: bool,
        action: Control,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(label)
            .cursor_pointer()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(if selected { 0x365e58 } else { 0x292c31 }))
            .hover(|s| s.bg(rgb(0x41464d)))
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.control(action, window, cx);
                cx.notify();
            }))
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.integrated && self.player.is_some() {
            self.drive(window, cx);
        } else if self.player.is_some() || (self.pattern && self.path.is_none()) {
            window.request_animation_frame();
            if self.player.as_ref().is_some_and(Player::tracing) {
                println!("DRAW {:.6}", epoch());
            }
            if let Some(player) = self.player.as_mut() {
                let start = Instant::now();
                if let Some(p) = player.take() {
                    self.source.clear(window);
                    self.source.frame = Some(Frame::Video(p.buffer.0.clone()));
                    if player.submit(&p, start) {
                        let generation = self.generation;
                        cx.on_next_frame(window, move |this, _, _| {
                            if this.generation == generation
                                && let Some(player) = this.player.as_mut()
                            {
                                player.callbacks += 1
                            }
                        });
                    }
                } else if player.finished() && player.seconds.is_some() {
                    player.report();
                    let ok = player.successful() && player.callbacks > 0;
                    self.player = None;
                    if !ok {
                        std::process::exit(1)
                    }
                    cx.quit();
                }
            } else if self.path.is_none() {
                self.update_video(window, cx);
            }
        }
        let (w, fps) = MODES[self.mode];
        let s = &self.stats;
        let status = format!(
            "제출  {:.1} FPS      준비  {:.2} ms      누락  {}      {} × {}      {}",
            s.submitted as f64 / s.elapsed().max(1. / fps as f64),
            s.mean(),
            s.slots - s.submitted,
            w,
            w * 9 / 16,
            if self.image {
                "Image · Metal"
            } else {
                "420f · Metal"
            }
        );
        let file = self.path.is_some();
        let playing = self.player.as_ref().is_some_and(|p| !p.finished());
        let status = match &self.player {
            Some(p) => format!(
                "H.264 · {}   {}",
                if self.integrated { "MTKView" } else { "GPUI" },
                p.status()
            ),
            None if self.failure.is_some() => "재생 중단".into(),
            None if !file && !self.pattern => "로컬 재생 · 미연결".into(),
            None if file => "정지 · 재생을 누르면 처음부터 시작합니다".to_string(),
            _ => status,
        };
        let video = match &self.source.frame {
            Some(Frame::Video(_)) if self.surface.is_some() => div().size_full().into_any_element(),
            Some(Frame::Video(v)) => surface(v.clone()).size_full().into_any_element(),
            Some(Frame::Image(i)) => img(i.clone())
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(if let Some(reason) = self.failure {
                    reason
                } else if !file && !self.pattern {
                    "로컬 H.264 파일을 열거나 합성 패턴을 선택하세요"
                } else if playing {
                    "프레임 대기 중"
                } else {
                    "로컬 파일 · 정지"
                })
                .into_any_element(),
        };
        let [down, up, mods, moves, clicks, scroll, focus] = self.events;
        let pos = self
            .input
            .pointer
            .map(|(x, y)| format!("{x:.3}, {y:.3}"))
            .unwrap_or_else(|| "영역 밖".into());
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x191b1f))
            .text_color(rgb(0xeff2f4))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.platform && matches!(e.keystroke.key.as_str(), "w" | "q") {
                    window.remove_window()
                } else if this.input.selected
                    && !e.keystroke.modifiers.platform
                    && this.focus.is_focused(window)
                {
                    this.input.keys.insert(e.keystroke.key.clone());
                    this.events[0] += 1;
                    cx.notify()
                }
            }))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                if this.input.keys.remove(&e.keystroke.key) {
                    this.events[1] += 1;
                    cx.notify()
                }
            }))
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| {
                if this.input.selected {
                    this.input.modifiers = e.modifiers;
                    this.events[2] += 1;
                    cx.notify()
                }
            }))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                if this.locate(e.position, window) {
                    this.events[3] += 1;
                    if e.pressed_button
                        .is_some_and(|b| this.input.buttons.contains(&b))
                    {
                        this.input.drags += 1
                    }
                }
                if this.details {
                    cx.notify()
                }
            }))
            .on_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, window, cx| {
                if this.locate(e.position, window) {
                    this.input.selected = true;
                    this.input.modifiers = e.modifiers;
                    if !this.input.buttons.contains(&e.button) {
                        this.input.buttons.push(e.button)
                    }
                    this.events[4] += 1
                } else {
                    this.input.reset()
                }
                cx.notify()
            }))
            .map(|mut root| {
                root.interactivity().on_any_mouse_up(cx.listener(
                    |this, e: &MouseUpEvent, window, _| {
                        this.locate(e.position, window);
                        this.input.buttons.retain(|b| *b != e.button)
                    },
                ));
                root
            })
            .on_scroll(cx.listener(|this, e: &ScrollEvent, window, cx| {
                if this.locate(e.position, window) {
                    this.events[5] += 1;
                    cx.notify()
                }
            }));
        root.child(
                div()
                    .flex()
                    .items_center()
                    .h(px(TOP))
                    .flex_none()
                    .px_4()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .child("Mote"),
                    )
                    .child(
                        div()
                            .ml_3()
                            .flex_1()
                            .text_color(rgb(0xa7cec4))
                            .child(if self.bench {
                                "측정 중 · 미연결"
                            } else {
                                if self.failure.is_some() {
                                    "재생 오류"
                                } else if playing && self.source.frame.is_none() {
                                    "로딩 중"
                                } else if playing {
                                    "로컬 재생"
                                } else if file {
                                    "재생 종료"
                                } else if self.pattern {
                                    "합성 패턴"
                                } else {
                                    "로컬 · 대기"
                                }
                            }),
                    )
                    .child(self.button("파일 열기", false, Control::Open, cx))
                    .child(self.button("합성", self.pattern && !file, Control::Pattern, cx))
                    .when(file, |row| {
                        row.child(self.button(
                            if playing { "정지" } else { "재생" },
                            playing,
                            Control::Playback,
                            cx,
                        ))
                        .child(self.button(
                            "반복",
                            self.repeat,
                            Control::Repeat,
                            cx,
                        ))
                    })
                    .when(!file && self.pattern, |row| {
                        row.child(self.button("FHD", w == 1920, Control::Resolution(0), cx))
                            .child(self.button("QHD", w == 2560, Control::Resolution(1), cx))
                    })
                    .child(div().w(px(10.)))
                    .child(self.button("30 FPS", fps == 30, Control::Rate(0), cx))
                    .child(self.button("60 FPS", fps == 60, Control::Rate(1), cx))
                    .child(div().w(px(10.)))
                    .child(self.button("진단", self.details, Control::Details, cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(rgb(0x090b0c))
                    .child(video),
            )
            .when(self.details, |view| {
                view.child(
                    div()
                        .h(px(PANEL))
                        .flex_none()
                        .px_4()
                        .bg(rgba(0x101216ee))
                        .child(div().child(format!(
                            "키 ↓ {down}  ↑ {up}   보조 {mods}   포커스 {focus}   오류 {}",
                            s.failures
                        )))
                        .child(div().child(format!(
                            "이동 {moves}   클릭 {clicks}   스크롤 {scroll}   위치 {pos}   진입 {}  이탈 {}  드래그 {}", self.input.entries,self.input.exits,self.input.drags
                        ))),
                )
            })
            .child(
                div()
                    .h(px(FOOT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_4()
                    .text_color(rgb(0xc3ccd2))
                    .child(status),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, DevicePixels, FOOT, MODES, ObjectFit, TOP, point, px, size};

    fn normalize(w: f32, h: f32, x: f32, y: f32) -> Option<(f32, f32)> {
        super::normalize(w, h, x, y, 16. / 9., FOOT)
    }

    #[test]
    fn corners_and_bars_with_panel() {
        for scale in [1., 2.] {
            for (u, v) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.), (0.5, 0.5)] {
                let pos = super::normalize(
                    1000.,
                    744.,
                    (100. + u * 800.) * scale / scale,
                    (TOP + v * 600.) * scale / scale,
                    4. / 3.,
                    FOOT + super::PANEL,
                );
                assert_eq!(pos, Some((u, v)));
            }
        }
        assert_eq!(super::normalize(1000., 744., 99., 200., 4. / 3., 88.), None);
        assert_eq!(
            super::normalize(1000., 744., 500., 657., 4. / 3., 88.),
            None
        );
    }
    #[test]
    fn drag_exit_and_focus_reset() {
        let mut input = super::Input::default();
        input.update(Some((0.4, 0.3)));
        input.buttons.push(super::MouseButton::Left);
        input.keys.insert("a".into());
        input.selected = true;
        input.update(None);
        assert!(input.buttons.is_empty());
        assert_eq!((input.entries, input.exits), (1, 1));
        input.reset();
        assert!(!input.selected && input.keys.is_empty());
    }

    #[test]
    fn pointer_matches_gpui_contain_after_resize() {
        for (w, h) in [(1024., 673.), (800., 900.), (1200., 420.)] {
            let bounds = Bounds {
                origin: point(px(0.), px(TOP)),
                size: size(px(w), px(h - TOP - FOOT)),
            };
            for (width, _) in MODES {
                let rect = ObjectFit::Contain.get_bounds(
                    bounds,
                    size(
                        DevicePixels(width as i32),
                        DevicePixels((width * 9 / 16) as i32),
                    ),
                );
                for (u, v) in [(0., 0.), (0.5, 0.5), (0.75, 0.25), (1., 1.)] {
                    let p = rect.origin + point(rect.size.width * u, rect.size.height * v);
                    let (x, y) = normalize(w, h, p.x.into(), p.y.into()).unwrap();
                    assert!((x - u).abs() < 0.0001 && (y - v).abs() < 0.0001);
                }
            }
        }
    }

    #[test]
    fn excludes_bars_and_controls() {
        assert_eq!(normalize(800., 900., 400., 100.), None);
        assert_eq!(normalize(1200., 420., 5., 200.), None);
        assert_eq!(normalize(1024., 672., 500., 20.), None);
        assert_eq!(normalize(1024., 672., 500., 660.), None);
    }
}

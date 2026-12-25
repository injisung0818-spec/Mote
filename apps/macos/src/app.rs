#[path = "ui_test.rs"]
mod ui_test;
use crate::{decoder::FULL, player::Player};
use crate::{
    diagnostics::{Stats, epoch},
    render::{Frame, Source},
};
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::atomic::Ordering, time::Instant};

// 프로세스당 자동 측정 창 하나만 열고 정상적으로 집계한 경우에만 성공한다.
static COMPLETED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn run() -> crate::annex::Result<()> {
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
    if std::env::var_os("MOTE_H264").is_some()
        && std::env::var_os("MOTE_SECONDS").is_some()
        && !COMPLETED.load(Ordering::Acquire)
    {
        return Err("GPUI 측정 미완료");
    }
    Ok(())
}

const MODES: [(usize, usize); 4] = [(1920, 30), (1920, 60), (2560, 30), (2560, 60)];
const TOP: f32 = 56.;
const FOOT: f32 = 40.;
fn normalize(w: f32, h: f32, x: f32, y: f32) -> Option<(f32, f32)> {
    let width = w.min((h - TOP - FOOT) * 16. / 9.);
    let height = width * 9. / 16.;
    let u = (x - (w - width) / 2.) / width;
    let v = (y - TOP - (h - TOP - FOOT - height) / 2.) / height;
    ((0.0..=1.).contains(&u) && (0.0..=1.).contains(&v)).then_some((u, v))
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
    pointer: Option<(f32, f32)>,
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
            this.pointer = None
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
                crate::decoder::FULL,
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
                let _ = this.update_in(cx, |this, _, cx| {
                    if let Some(p) = this.player.as_mut() {
                        eprintln!("표시 갱신 중단 또는 시간 초과 · 측정 제외");
                        p.report();
                    }
                    cx.quit();
                });
            })
            .detach()
        }
        let path = player.as_ref().map(|p| p.path.clone());
        let mode = usize::from(player.as_ref().is_some_and(|p| p.fps == 60));
        Self {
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
            pointer: None,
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

    fn restart(&mut self, window: &mut Window) {
        self.generation += 1;
        self.player = None;
        self.source.clear(window);
        if let Some(path) = &self.path {
            self.player = Some(Player::new(
                path.clone(),
                MODES[self.mode].1 as i32,
                FULL,
                None,
                self.repeat,
            ));
        }
    }
    fn control(&mut self, action: Control, window: &mut Window, cx: &mut Context<Self>) {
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
                self.path = None;
                self.restart(window);
                self.select(self.mode, window)
            }
            Control::Playback => {
                if self.player.as_ref().is_some_and(|p| !p.finished()) {
                    self.player = None;
                    self.source.clear(window);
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
        window.request_animation_frame();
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
                COMPLETED.store(
                    player.successful() && player.callbacks > 0,
                    Ordering::Release,
                );
                cx.quit();
            }
        } else if self.path.is_none() {
            self.update_video(window, cx);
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
            Some(p) => p.status(),
            None if file => "정지 · 재생을 누르면 처음부터 시작합니다".to_string(),
            _ => status,
        };
        let video = match &self.source.frame {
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
                .child(if playing {
                    "프레임 대기 중"
                } else {
                    "로컬 파일 · 정지"
                })
                .into_any_element(),
        };
        let [down, up, mods, moves, clicks, scroll, focus] = self.events;
        let pos = self
            .pointer
            .map(|(x, y)| format!("{x:.3}, {y:.3}"))
            .unwrap_or_else(|| "영역 밖".into());
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x191b1f))
            .text_color(rgb(0xeff2f4))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, _| {
                this.events[0] += 1;
                if e.keystroke.modifiers.platform && matches!(e.keystroke.key.as_str(), "w" | "q") {
                    window.remove_window()
                }
            }))
            .on_key_up(cx.listener(|this, _, _, _| this.events[1] += 1))
            .on_modifiers_changed(cx.listener(|this, _, _, _| this.events[2] += 1))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, _| {
                this.events[3] += 1;
                let size = window.viewport_size();
                this.pointer = normalize(
                    size.width.into(),
                    size.height.into(),
                    e.position.x.into(),
                    e.position.y.into(),
                );
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.events[4] += 1),
            )
            .on_scroll(cx.listener(|this, _, _, _| this.events[5] += 1))
            .child(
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
                                "테스트 · 미연결"
                            }),
                    )
                    .child(self.button("파일 열기", false, Control::Open, cx))
                    .child(self.button("합성", !file, Control::Pattern, cx))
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
                    .when(!file, |row| {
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
                    .child(video)
                    .when(self.details, |view| {
                        view.child(
                            div()
                                .absolute()
                                .top_3()
                                .left_3()
                                .rounded_md()
                                .p_3()
                                .bg(rgba(0x101216ee))
                                .child(div().child(format!(
                                    "키 ↓ {down}  ↑ {up}   보조 {mods}   포커스 {focus}   오류 {}",
                                    s.failures
                                )))
                                .child(div().child(format!(
                                    "이동 {moves}   클릭 {clicks}   스크롤 {scroll}   위치 {pos}"
                                ))),
                        )
                    }),
            )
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
    use super::{Bounds, DevicePixels, FOOT, MODES, ObjectFit, TOP, normalize, point, px, size};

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

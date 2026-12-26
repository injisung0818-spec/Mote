//! 화면 잠금 시에도 앱 이벤트 루프에서 뷰를 직접 그려 전환을 검사한다.
//! 디스플레이 표시율 측정에는 사용하지 않는다.
use super::*;

pub(super) fn schedule(window: &Window, cx: &Context<Viewer>) {
    if std::env::var_os("MOTE_WINDOW_TEST").is_some() {
        return exercise_window(window, cx);
    }
    cx.spawn_in(window, async move |this, cx| {
        for step in 0..100 {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(50))
                .await;
            if cx
                .update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    if matches!(step, 5 | 15 | 25) {
                        exercise_input(window, cx)
                    }
                })
                .is_err()
            {
                return;
            }
            let result = this.update_in(cx, |v, window, cx| {
                match step {
                    6 | 16 | 26 => {
                        let n = (step + 4) / 10;
                        println!("입력 검사 {:?} 드래그 {}", v.events, v.input.drags);
                        if !matches!(v.source.frame, Some(Frame::Video(_)))
                            || v.events[0] < n
                            || v.events[1] < n
                            || v.events[4] != n
                            || v.events[5] < n
                            || v.input.drags < n
                            || !v.input.buttons.is_empty()
                            || v.input.selected
                        {
                            return false;
                        }
                        v.control(Control::Playback, window, cx);
                        if v.player.is_some() || v.source.frame.is_some() {
                            return false;
                        }
                    }
                    7 | 17 | 27 => v.control(Control::Playback, window, cx),
                    10 => v.control(Control::Details, window, cx),
                    11 => window.resize(size(px(860.), px(360.))),
                    13 => window.resize(size(px(860.), px(880.))),
                    14 => window.resize(size(px(1320.), px(380.))),
                    18 => v.control(Control::Details, window, cx),
                    19 => v.control(Control::Details, window, cx),
                    21 => window.resize(size(px(920.), px(570.))),
                    22 => {
                        if let Some(other) = std::env::var_os("MOTE_SWITCH_FILE") {
                            v.path = Some(other.into());
                            v.restart(window)
                        }
                    }
                    12 => window.resize(size(px(920.), px(570.))),
                    20 => v.control(Control::Rate(0), window, cx),
                    30 => v.control(Control::Rate(1), window, cx),
                    31 => v.control(Control::Repeat, window, cx),
                    86 => {
                        if !v
                            .player
                            .as_ref()
                            .is_some_and(|p| p.finished() && p.successful())
                        {
                            return false;
                        }
                        println!("파일 끝 확인");
                        v.control(Control::Pattern, window, cx);
                        v.control(Control::Resolution(1), window, cx);
                    }
                    96 => {
                        if v.stats.submitted == 0
                            || v.stats.failures != 0
                            || !v.details
                            || v.mode != 3
                        {
                            return false;
                        }
                        println!(
                            "UI 검사 통과 {:?} {}",
                            window.viewport_size(),
                            v.stats.submitted
                        );
                        window.remove_window();
                    }
                    _ => {}
                }
                true
            });
            match result {
                Ok(true) => {}
                Ok(false) => {
                    eprintln!("UI 검사 실패 {step}");
                    std::process::exit(1)
                }
                Err(_) => return,
            }
        }
    })
    .detach()
}

// 일반 화면 갱신을 사용한다. 최소화 중에는 그리기 콜백이 없어도 타이머가 복원을 요청한다.
fn exercise_window(window: &Window, cx: &Context<Viewer>) {
    cx.spawn_in(window, async move |this, cx| {
        for step in 0..=10 {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
            let ok = this.update_in(cx, |v, window, cx| {
                let visible = crate::metal::visible();
                let active = window.is_window_active();
                let full = window.is_fullscreen();
                let playing = v.player.as_ref().is_some_and(Player::successful)
                    && matches!(v.source.frame, Some(Frame::Video(_)));
                println!(
                    "창 검사 {step} 가시={visible} 활성={active} 전체={full} 재생={playing} {:?}",
                    window.viewport_size()
                );
                match step {
                    0 if playing && visible => window.resize(size(px(920.), px(570.))),
                    1 if playing
                        && visible
                        && window.viewport_size() == size(px(920.), px(570.)) =>
                    {
                        window.toggle_fullscreen()
                    }
                    2 if playing && visible && full => window.toggle_fullscreen(),
                    3 if playing && visible && !full => window.minimize_window(),
                    4 if !visible && !active => {
                        cx.activate(true);
                        window.activate_window()
                    }
                    5 if playing && visible && active => v.control(Control::Rate(0), window, cx),
                    6 if playing && v.player.as_ref().is_some_and(|p| p.fps == 30) => {
                        v.control(Control::Rate(1), window, cx)
                    }
                    7 if playing && v.player.as_ref().is_some_and(|p| p.fps == 60) => {
                        v.control(Control::Playback, window, cx)
                    }
                    8 | 9 if v.player.is_none() && v.source.frame.is_none() => {}
                    10 if v.player.is_none() => {
                        println!("창 검사 통과");
                        window.remove_window();
                    }
                    _ => return false,
                }
                true
            });
            if !matches!(ok, Ok(true)) {
                eprintln!("창 검사 실패 {step}");
                std::process::exit(1);
            }
        }
    })
    .detach()
}

// 실제 창의 GPUI 이벤트 라우터를 거친다. 시스템 전역으로 입력을 보내지 않는다.
fn exercise_input(window: &mut Window, cx: &mut App) {
    let position = point(
        window.viewport_size().width * 0.5,
        window.viewport_size().height * 0.5,
    );
    let key = Keystroke::parse("a").unwrap();
    for event in [
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }),
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            click_count: 1,
            ..Default::default()
        }),
        PlatformInput::KeyDown(KeyDownEvent {
            keystroke: key.clone(),
            is_held: false,
            prefer_character_input: false,
        }),
        PlatformInput::ModifiersChanged(ModifiersChangedEvent::default()),
        PlatformInput::KeyUp(KeyUpEvent { keystroke: key }),
        PlatformInput::MouseMove(MouseMoveEvent {
            position: position + point(px(10.), px(10.)),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        }),
        PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(10.), px(5.)),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            ..Default::default()
        }),
        PlatformInput::Scroll(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0., 1.)),
            ..Default::default()
        }),
        PlatformInput::MouseDown(MouseDownEvent {
            position: point(px(10.), px(5.)),
            ..Default::default()
        }),
        PlatformInput::MouseUp(MouseUpEvent {
            position: point(px(10.), px(5.)),
            ..Default::default()
        }),
    ] {
        window.dispatch_event(event, cx);
    }
}

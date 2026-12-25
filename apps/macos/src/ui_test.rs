//! 화면 잠금 시에도 앱 이벤트 루프에서 뷰를 직접 그려 전환을 검사한다.
//! 디스플레이 표시율 측정에는 사용하지 않는다.
use super::*;

pub(super) fn schedule(window: &Window, cx: &Context<Viewer>) {
    cx.spawn_in(window, async move |this, cx| {
        for step in 0..100 {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(50))
                .await;
            if cx
                .update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .is_err()
            {
                return;
            }
            let result = this.update_in(cx, |v, window, cx| {
                match step {
                    6 | 16 | 26 => {
                        if !matches!(v.source.frame, Some(Frame::Video(_))) {
                            return false;
                        }
                        v.control(Control::Playback, window, cx);
                        if v.player.is_some() || v.source.frame.is_some() {
                            return false;
                        }
                    }
                    7 | 17 | 27 => v.control(Control::Playback, window, cx),
                    10 => v.control(Control::Details, window, cx),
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

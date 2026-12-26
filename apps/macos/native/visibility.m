#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

// 시험용 가림 창은 영상과 별도로 포커스를 받을 수 있어야 한다.
@interface MoteCover : NSWindow
@end
@implementation MoteCover
- (BOOL)canBecomeKeyWindow { return YES; }
@end

static __weak NSWindow *watched;

static void transition(NSWindow *video, NSWindow *cover, NSInteger phase) {
    NSRect area = video.frame;
    NSRect screen = video.screen.visibleFrame;
    switch (phase) {
    case 1: // 대상 창 바깥에서 키 포커스만 가져간다.
        [cover setFrame:NSMakeRect(NSMinX(screen), NSMinY(screen), 64, 64) display:YES];
        [cover makeKeyAndOrderFront:nil];
        break;
    case 2:
        area.size.width /= 2;
        [cover setFrame:area display:YES];
        break;
    case 3:
        [cover setFrame:NSInsetRect(area, -10, -10) display:YES];
        [cover makeKeyAndOrderFront:nil];
        break;
    case 5:
        [video miniaturize:nil];
        break;
    case 7: // 보조 창이 전체 화면 Space로 이동한다. 대상 창의 실제 Space 상태는 따로 검사한다.
        [cover setFrame:NSInsetRect(area, 40, 40) display:YES];
        [cover makeKeyAndOrderFront:nil];
        [cover toggleFullScreen:nil];
        break;
    case 8:
        if (cover.styleMask & NSWindowStyleMaskFullScreen)
            [cover toggleFullScreen:nil];
        break;
    case 10:
        [video toggleFullScreen:nil];
        break;
    case 11:
        if (video.styleMask & NSWindowStyleMaskFullScreen)
            [video toggleFullScreen:nil];
        break;
    default:
        [cover orderOut:nil];
        if (video.miniaturized)
            [video deminiaturize:nil];
        [video makeKeyAndOrderFront:nil];
        break;
    }
}

// 첫 제출 시 한 번 등록한다. 이후에는 표시 링크나 새 디코딩 출력에 의존하지 않는다.
void mote_watch(void) {
    NSWindow *target = NSApp.mainWindow ?: NSApp.keyWindow;
    if (!target) {
        for (NSWindow *w in NSApp.windows)
            if (w.contentView.bounds.size.width >= 320 && w.visible) {
                target = w;
                break;
            }
    }
    // 한 창에서 파일이나 FPS를 바꿔 Player를 다시 만들어도 타이머는 하나만 둔다.
    if (!target || watched == target)
        return;
    watched = target;
    __weak NSWindow *weakWindow = target;
    MoteCover *cover = nil;
    const char *scenario = getenv("MOTE_OCCLUSION_TEST");
    bool hold = scenario && !strcmp(scenario, "hold");
    if (scenario) {
        cover = [[MoteCover alloc] initWithContentRect:NSMakeRect(0, 0, 64, 64)
                                           styleMask:NSWindowStyleMaskBorderless
                                             backing:NSBackingStoreBuffered defer:NO];
        cover.opaque = YES;
        cover.backgroundColor = NSColor.darkGrayColor;
        cover.collectionBehavior = NSWindowCollectionBehaviorFullScreenPrimary;
        cover.releasedWhenClosed = NO;
    }
    __block NSInteger last = -1;
    double begin = CACurrentMediaTime();
    NSTimer *timer = [NSTimer timerWithTimeInterval:cover ? 0.05 : 1.0 repeats:YES block:^(NSTimer *t) {
        NSWindow *window = weakWindow;
        if (!window) {
            [cover close];
            [t invalidate];
            return;
        }
        double elapsed = CACurrentMediaTime() - begin;
        NSInteger step = cover ? MIN(24, (NSInteger)(elapsed / 6)) : 0;
        if (hold)
            step = elapsed < 6 ? 0 : (elapsed < 66 ? 3 : 4);
        if (step != last && cover) {
            fprintf(stderr, "STEP %ld %.6f\n", (long)step, CACurrentMediaTime());
            transition(window, cover, step % 12);
            last = step;
        }
        fprintf(stderr, "STATE %ld %.6f %.6f %d %d %d %d %d\n", (long)step, CACurrentMediaTime(),
                NSDate.date.timeIntervalSince1970,
                !!(window.occlusionState & NSWindowOcclusionStateVisible), window.keyWindow,
                window.miniaturized, window.onActiveSpace, !!(window.styleMask & NSWindowStyleMaskFullScreen));
    }];
    [NSRunLoop.mainRunLoop addTimer:timer forMode:NSRunLoopCommonModes];
}

bool mote_window_visible(void) {
    @autoreleasepool {
        NSWindow *window = watched ?: NSApp.mainWindow;
        return window.visible && !window.miniaturized &&
               (window.occlusionState & NSWindowOcclusionStateVisible);
    }
}

#import <AppKit/AppKit.h>
#import <CoreVideo/CoreVideo.h>
#import <MetalKit/MetalKit.h>

// SDR BT.709의 비선형 RGB 코드값으로 변환한다. 다른 행렬이나 HDR은 이 비교의 대상이 아니다.
static NSString *const shader =
    @"#include <metal_stdlib>\n"
     "using namespace metal;\n"
     "struct V{float4 pos [[position]];float2 uv;};\n"
     "vertex V mote_vertex(uint i [[vertex_id]]){float2 p=float2(i&1,i>>1);"
     "return {float4(p*float2(2,-2)+float2(-1,1),0,1),p};}\n"
     "fragment float4 convert(V v [[stage_in]],texture2d<float> y [[texture(0)]],"
     "texture2d<float> c [[texture(1)]],constant uint& limited [[buffer(0)]]){"
     "constexpr sampler s(filter::linear,address::clamp_to_edge);"
     "float l=y.sample(s,v.uv).r; float2 uv=c.sample(s,v.uv).rg-128.0/255.0;"
     "if(limited){l=(255*l-16)/219;uv*=255.0/224.0;}"
     "return float4(l+1.5748*uv.y,l-0.187324*uv.x-0.468124*uv.y,l+1.8556*uv.x,1);}";

@interface MoteMetal : NSObject <MTKViewDelegate> {
  @public
    CVMetalTextureCacheRef cache;
    CVMetalTextureRef planes[2];
    CVPixelBufferRef input;
    id<MTLCommandBuffer> command;
    id<MTLTexture> target;
    id<MTLCommandQueue> queue;
    id<MTLRenderPipelineState> pipeline;
    MTKView *view;
    NSWindow *window;
    bool trace;
    int64_t frame;
    double submitted, lastSample;
    NSUInteger targetBytes;
}
@end

@implementation MoteMetal
- (void)releaseFrame {
    [command waitUntilCompleted];
    command = nil;
    for (int i = 0; i < 2; i++) {
        if (planes[i])
            CFRelease(planes[i]);
        planes[i] = NULL;
    }
    if (input)
        CVPixelBufferRelease(input);
    input = NULL;
}
- (void)dealloc {
    [self releaseFrame];
    if (cache)
        CFRelease(cache);
}
- (void)mtkView:(MTKView *)v drawableSizeWillChange:(CGSize)size {
    (void)v;
    (void)size;
}
- (void)drawInMTKView:(MTKView *)v {
    if (trace)
        fprintf(stderr, "DRAW %.6f\n", NSDate.date.timeIntervalSince1970);
    if (!input || command)
        return;
    MTLRenderPassDescriptor *pass = v.currentRenderPassDescriptor;
    id<CAMetalDrawable> drawable = v.currentDrawable;
    if (pass && drawable)
        [self encode:pass drawable:drawable];
}
- (void)encode:(MTLRenderPassDescriptor *)pass drawable:(id<CAMetalDrawable>)drawable {
    double start = trace ? CACurrentMediaTime() : 0;
    size_t w = CVPixelBufferGetWidth(input), h = CVPixelBufferGetHeight(input);
    for (int i = 0; i < 2; i++) {
        CVReturn r = CVMetalTextureCacheCreateTextureFromImage(
            NULL, cache, input, NULL, i ? MTLPixelFormatRG8Unorm : MTLPixelFormatR8Unorm,
            CVPixelBufferGetWidthOfPlane(input, i), CVPixelBufferGetHeightOfPlane(input, i), i,
            &planes[i]);
        if (r || !planes[i] || !CVMetalTextureGetTexture(planes[i]))
            return;
    }
    double textured = trace ? CACurrentMediaTime() : 0;
    id<MTLTexture> dst = pass.colorAttachments[0].texture;
    if (trace)
        targetBytes = dst.allocatedSize;
    double scale = MIN((double)dst.width / w, (double)dst.height / h);
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLRenderCommandEncoder> enc = [cmd renderCommandEncoderWithDescriptor:pass];
    if (!enc)
        return;
    [enc setViewport:(MTLViewport){(dst.width - w * scale) / 2, (dst.height - h * scale) / 2,
                                   w * scale, h * scale, 0, 1}];
    [enc setRenderPipelineState:pipeline];
    uint32_t limited =
        CVPixelBufferGetPixelFormatType(input) == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
    [enc setFragmentBytes:&limited length:sizeof(limited) atIndex:0];
    for (int i = 0; i < 2; i++)
        [enc setFragmentTexture:CVMetalTextureGetTexture(planes[i]) atIndex:i];
    [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    [enc endEncoding];
    if (drawable) {
        if (trace) {
            // 지연된 콜백은 번호만 복사한다. 뷰와 명령 버퍼를 캡처하지 않는다.
            int64_t number = frame;
            [drawable addPresentedHandler:^(id<MTLDrawable> shown) {
                fprintf(stderr, "DISPLAY %lld %.9f\n", number, shown.presentedTime);
            }];
        }
        [cmd presentDrawable:drawable];
    }
    if (trace)
        submitted = CACurrentMediaTime();
    [cmd commit];
    command = cmd;
    if (trace)
        fprintf(stderr, "METAL %lld %.9f %.9f %.9f %.9f\n", frame, start, textured, submitted,
                CACurrentMediaTime());
}
@end

void *mote_metal_new(bool visible) {
    @autoreleasepool {
        MoteMetal *m = [MoteMetal new];
        m->trace = getenv("MOTE_TRACE") != NULL;
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        // 60 FPS 기준 약 9장의 재사용 시간이다. 할당량 상한이나 만료 즉시 반환을 보장하지 않는다.
        NSDictionary *attributes = @{
            (__bridge NSString *)kCVMetalTextureCacheMaximumTextureAgeKey : @0.15
        };
        if (!dev || CVMetalTextureCacheCreate(NULL, (__bridge CFDictionaryRef)attributes, dev,
                                               NULL, &m->cache))
            return NULL;
        m->queue = [dev newCommandQueue];
        NSError *error = nil;
        id<MTLLibrary> lib = [dev newLibraryWithSource:shader options:nil error:&error];
        if (!lib) {
            NSLog(@"%@", error);
            return NULL;
        }
        MTLRenderPipelineDescriptor *desc = [MTLRenderPipelineDescriptor new];
        desc.vertexFunction = [lib newFunctionWithName:@"mote_vertex"];
        desc.fragmentFunction = [lib newFunctionWithName:@"convert"];
        desc.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
        m->pipeline = [dev newRenderPipelineStateWithDescriptor:desc error:&error];
        if (!m->pipeline || !m->queue) {
            NSLog(@"%@", error);
            return NULL;
        }
        if (visible) {
            [NSApplication sharedApplication];
            [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
            [NSApp finishLaunching];
            NSRect rect = NSMakeRect(0, 0, 1024, 576);
            m->window = [[NSWindow alloc]
                initWithContentRect:rect
                          styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                    NSWindowStyleMaskResizable
                            backing:NSBackingStoreBuffered
                              defer:NO];
            if (getenv("MOTE_OCCLUSION_TEST"))
                m->window.styleMask |= NSWindowStyleMaskMiniaturizable;
            m->window.releasedWhenClosed = NO;
            m->window.title = @"Mote · MTKView · 로컬 테스트 · 미연결";
            m->view = [[MTKView alloc] initWithFrame:rect device:dev];
            m->view.paused = YES;
            m->view.clearColor = MTLClearColorMake(0, 0, 0, 1);
            m->view.delegate = m;
            m->window.contentView = m->view;
            [m->window center];
            [m->window makeKeyAndOrderFront:nil];
            [NSApp activateIgnoringOtherApps:YES];
        }
        return (__bridge_retained void *)m;
    }
}

int32_t mote_events(void *handle) {
    @autoreleasepool {
        MoteMetal *m = (__bridge MoteMetal *)handle;
        if (!m->window)
            return true;
        NSEvent *event;
        while ((event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                           untilDate:nil
                                              inMode:NSDefaultRunLoopMode
                                             dequeue:YES])) {
            [NSApp sendEvent:event];
        }
        [NSApp updateWindows];
        // 최소화 중에도 AppKit 이벤트를 계속 받아야 복원할 수 있다.
        if (m->window.miniaturized)
            return 2;
        if (!m->window.visible)
            return 0;
        return (m->window.occlusionState & NSWindowOcclusionStateVisible) ? 1 : 2;
    }
}

bool mote_submit(void *handle, CVPixelBufferRef buffer, bool readback, int64_t frame) {
    @autoreleasepool {
        MoteMetal *m = (__bridge MoteMetal *)handle;
        if (m->input || CVPixelBufferGetPlaneCount(buffer) != 2)
            return false;
        m->frame = frame;
        m->input = CVPixelBufferRetain(buffer);
        if (m->view) {
            [m->view draw];
        } else {
            size_t w = CVPixelBufferGetWidth(buffer), h = CVPixelBufferGetHeight(buffer);
            if (!m->target || m->target.width != w || m->target.height != h || readback) {
                MTLTextureDescriptor *desc = [MTLTextureDescriptor
                    texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                 width:w
                                                height:h
                                             mipmapped:NO];
                desc.usage = MTLTextureUsageRenderTarget;
                desc.storageMode = readback ? MTLStorageModeShared : MTLStorageModePrivate;
                m->target = [m->queue.device newTextureWithDescriptor:desc];
            }
            if (!m->target)
                return false;
            MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
            pass.colorAttachments[0].texture = m->target;
            pass.colorAttachments[0].loadAction = MTLLoadActionClear;
            pass.colorAttachments[0].storeAction = MTLStoreActionStore;
            [m encode:pass drawable:nil];
        }
        return m->command != nil;
    }
}

double mote_wait(void *handle, uint8_t *rgb) {
    @autoreleasepool {
        MoteMetal *m = (__bridge MoteMetal *)handle;
        [m->command waitUntilCompleted];
        double time = m->command.status == MTLCommandBufferStatusCompleted
                          ? m->command.GPUEndTime - m->command.GPUStartTime
                          : -1;
        if (rgb && time >= 0 && m->target.storageMode == MTLStorageModeShared) {
            for (int i = 0; i < 8; i++) {
                uint8_t bgra[4];
                [m->target getBytes:bgra
                        bytesPerRow:4
                         fromRegion:MTLRegionMake2D(m->target.width * (2 * i + 1) / 16,
                                                    m->target.height / 4, 1, 1)
                        mipmapLevel:0];
                for (int j = 0; j < 3; j++)
                    rgb[i * 3 + j] = bgra[2 - j];
            }
        }
        if (m->trace)
            fprintf(stderr, "GPU %lld %.9f %.9f %.9f\n", m->frame, m->command.GPUStartTime,
                    m->command.GPUEndTime, CACurrentMediaTime());
        if (m->trace && CACurrentMediaTime() - m->lastSample >= 1) {
            m->lastSample = CACurrentMediaTime();
            // GPU 완료 후 현재 프레임을 반납하기 직전의 논리적 할당량이다.
            fprintf(stderr, "MEM %lld %.6f %lu %zu %lu %lu %lu\n", m->frame, m->lastSample,
                    (unsigned long)m->queue.device.currentAllocatedSize,
                    CVPixelBufferGetDataSize(m->input),
                    (unsigned long)CVMetalTextureGetTexture(m->planes[0]).allocatedSize,
                    (unsigned long)CVMetalTextureGetTexture(m->planes[1]).allocatedSize,
                    (unsigned long)m->targetBytes);
        }
        [m releaseFrame];
        return time;
    }
}
void mote_metal_free(void *handle) {
    @autoreleasepool {
        MoteMetal *m = (__bridge_transfer MoteMetal *)handle;
        m->view.delegate = nil;
        if (!m->window) [m->view removeFromSuperview];
        [m->window close];
    }
}

// GPUI가 포인터와 포커스를 단독 소유한다.
@interface MoteSurface : MTKView
@end
@implementation MoteSurface
- (NSView *)hitTest:(NSPoint)point { return nil; }
- (BOOL)acceptsFirstResponder { return NO; }
@end

int mote_layout(void *handle, void *parent, double top, double bottom) {
    if (!NSThread.isMainThread) return -1;
    MoteMetal *m = (__bridge MoteMetal *)handle;
    NSView *host = (__bridge NSView *)parent;
    if (!host.window) return 0;
    if (!m->view) {
        MTKView *v = [[MoteSurface alloc] initWithFrame:NSZeroRect device:m->queue.device];
        if (!v) return -1;
        v.paused = YES;
        v.autoResizeDrawable = NO;
        v.clearColor = MTLClearColorMake(0, 0, 0, 1);
        v.delegate = m;
        m->view = v;
        [host addSubview:v];
        if (m->trace)
            fprintf(stderr, "ATTACH same=%d flipped=%d scale=%.1f\n",
                    v.window == host.window, host.isFlipped, host.window.backingScaleFactor);
    }
    MTKView *v = m->view;
    if (v.superview != host || v.window != host.window) return -1;
    NSRect rect = host.bounds;
    rect.origin.y += host.isFlipped ? top : bottom;
    rect.size.height = MAX(0, rect.size.height - top - bottom);
    if (!NSEqualRects(rect, v.frame)) v.frame = rect;
    CGSize pixels = [v convertSizeToBacking:v.bounds.size];
    if (!CGSizeEqualToSize(v.drawableSize, pixels)) {
        v.drawableSize = pixels;
        if (m->trace) fprintf(stderr, "LAYOUT %.0f %.0f %.0f %.0f\n",
                              rect.size.width, rect.size.height, pixels.width, pixels.height);
    }
    return pixels.width > 0 && pixels.height > 0 && !host.window.miniaturized &&
           (host.window.occlusionState & NSWindowOcclusionStateVisible) ? 1 : 0;
}

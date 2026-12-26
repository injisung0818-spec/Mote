#import <AppKit/AppKit.h>
#import <pthread.h>
#import <MetalKit/MetalKit.h>
#import <VideoToolbox/VideoToolbox.h>

typedef struct {
    VTDecompressionSessionRef session;
    CMVideoFormatDescriptionRef format;
    CVPixelBufferRef output;
    OSStatus status;
    CMTime pts;
    bool verified;
    bool trace;
    double callback, retainTime, callbackEnd;
    uint64_t callbackThread;
    bool synchronous;
} Decoder;

// 요청은 한 번에 하나이며 비동기 완료를 기다린 후에만 호출자가 결과를 읽는다.
static void decoded(void *context, void *source, OSStatus status, VTDecodeInfoFlags flags,
                    CVImageBufferRef image, CMTime pts, CMTime duration) {
    Decoder *d = context;
    (void)source;
    (void)duration;
    if (d->trace)
        d->callback = CACurrentMediaTime();
    d->status = status;
    if (!status && image && !(flags & kVTDecodeInfo_FrameDropped)) {
        d->output = CVPixelBufferRetain(image);
        d->pts = pts;
        if (d->trace)
            d->retainTime = CACurrentMediaTime() - d->callback;
    }
    if (d->trace) {
        pthread_threadid_np(NULL, &d->callbackThread);
        d->callbackEnd = CACurrentMediaTime();
    }
}

void mote_close(Decoder *d) {
    if (d->session) {
        VTDecompressionSessionWaitForAsynchronousFrames(d->session);
        VTDecompressionSessionInvalidate(d->session);
        CFRelease(d->session);
    }
    if (d->format)
        CFRelease(d->format);
    if (d->output)
        CVPixelBufferRelease(d->output);
    free(d);
}

Decoder *mote_open(const uint8_t *sps, size_t sn, const uint8_t *pps, size_t pn, uint32_t pixel) {
    @autoreleasepool {
        Decoder *d = calloc(1, sizeof(*d));
        if (!d)
            return NULL;
        d->trace = getenv("MOTE_TRACE") != NULL;
        d->synchronous = d->trace && getenv("MOTE_SYNC_TEST") != NULL;
        const uint8_t *sets[] = {sps, pps};
        size_t lengths[] = {sn, pn};
        OSStatus status = CMVideoFormatDescriptionCreateFromH264ParameterSets(
            NULL, 2, sets, lengths, 4, &d->format);
        NSDictionary *spec = @{
            (__bridge NSString *)
            kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder : @YES
        };
        NSDictionary *attrs = @{
            (__bridge NSString *)kCVPixelBufferPixelFormatTypeKey : @(pixel),
            (__bridge NSString *)kCVPixelBufferMetalCompatibilityKey : @YES,
            (__bridge NSString *)kCVPixelBufferIOSurfacePropertiesKey : @{}
        };
        VTDecompressionOutputCallbackRecord cb = {decoded, d};
        if (!status)
            status =
                VTDecompressionSessionCreate(NULL, d->format, (__bridge CFDictionaryRef)spec,
                                             (__bridge CFDictionaryRef)attrs, &cb, &d->session);
        if (status) {
            mote_close(d);
            return NULL;
        }
        return d;
    }
}

static void describe(CVPixelBufferRef buffer) {
    CFStringRef keys[] = {kCVImageBufferYCbCrMatrixKey, kCVImageBufferColorPrimariesKey,
                          kCVImageBufferTransferFunctionKey};
    CFStringRef expected[] = {kCVImageBufferYCbCrMatrix_ITU_R_709_2,
                              kCVImageBufferColorPrimaries_ITU_R_709_2,
                              kCVImageBufferTransferFunction_ITU_R_709_2};
    printf("pixel=%08x iosurface=%d size=%zux%zu", CVPixelBufferGetPixelFormatType(buffer),
           CVPixelBufferGetIOSurface(buffer) != NULL, CVPixelBufferGetWidth(buffer),
           CVPixelBufferGetHeight(buffer));
    for (int i = 0; i < 3; i++) {
        CFTypeRef value = CVBufferCopyAttachment(buffer, keys[i], NULL);
        // 임의 메타데이터는 로그에 출력하지 않는다.
        printf(" %s=%s", ((const char *[]){"matrix", "primaries", "transfer"})[i],
               !value                        ? "missing"
               : CFEqual(value, expected[i]) ? "709"
                                             : "other");
        if (value)
            CFRelease(value);
    }
    puts(" hw=1");
    fflush(stdout);
}

int mote_decode(Decoder *d, const uint8_t *bytes, size_t length, int64_t index, int fps,
                CVPixelBufferRef *out) {
    @autoreleasepool {
        double begin = d->trace ? CACurrentMediaTime() : 0;
        uint64_t cpu = 0, waitCpu = 0, worker = 0;
        double request = 0, returned = 0, waited = 0;
        CMBlockBufferRef block = NULL;
        CMSampleBufferRef sample = NULL;
        CMSampleTimingInfo time = {CMTimeMake(1, fps), CMTimeMake(index, fps), kCMTimeInvalid};
        OSStatus status = CMBlockBufferCreateWithMemoryBlock(
            NULL, NULL, length, kCFAllocatorDefault, NULL, 0, length, 0, &block);
        if (!status)
            status = CMBlockBufferReplaceDataBytes(bytes, block, 0, length);
        if (!status)
            status =
                CMSampleBufferCreateReady(NULL, block, d->format, 1, 1, &time, 1, &length, &sample);
        if (!status) {
            d->status = 0;
            if (d->trace) {
                pthread_threadid_np(NULL, &worker);
                request = CACurrentMediaTime();
            }
            status = VTDecompressionSessionDecodeFrame(
                d->session, sample, d->synchronous ? 0 : kVTDecodeFrame_EnableAsynchronousDecompression,
                NULL, NULL);
            if (d->trace) {
                returned = CACurrentMediaTime();
                cpu = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID);
            }
            // 진단용 동기 모드는 비동기·시간순 재정렬 플래그를 모두 끈다.
            // 이때 SDK가 DecodeFrame 반환 전 콜백 완료를 보장한다.
            OSStatus wait = d->synchronous ? 0 : VTDecompressionSessionWaitForAsynchronousFrames(d->session);
            if (d->trace) {
                waited = CACurrentMediaTime();
                waitCpu = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - cpu;
            }
            if (!status)
                status = wait ? wait : d->status;
        }
        if (sample)
            CFRelease(sample);
        if (block)
            CFRelease(block);
        if (status)
            return status;
        if (!d->output || !CVPixelBufferGetIOSurface(d->output) ||
            CMTimeCompare(time.presentationTimeStamp, d->pts) != 0)
            return -1;
        if (!d->verified) {
            CFTypeRef hw = NULL;
            status = VTSessionCopyProperty(
                d->session, kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder, NULL,
                &hw);
            d->verified = !status && hw && CFEqual(hw, kCFBooleanTrue);
            if (hw)
                CFRelease(hw);
            if (!d->verified)
                return -2;
            describe(d->output);
        }
        // 콜백 필드는 비동기 대기가 성공한 뒤에만 읽는다. 단위는 초다.
        if (d->trace)
            fprintf(stderr, "VT %lld %.9f %.9f %.9f %.9f %.9f %.9f %.9f\n", index,
                    begin, request, returned, d->callback, waited, d->retainTime, CACurrentMediaTime());
        if (d->trace)
            fprintf(stderr, "CALL %lld %.9f %llu %d %d\n", index, d->callbackEnd, waitCpu,
                    worker == d->callbackThread, d->synchronous);
        *out = d->output;
        d->output = NULL;
        return 0;
    }
}

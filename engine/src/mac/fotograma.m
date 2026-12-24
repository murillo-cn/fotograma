// Parte nativa do macOS: Metal (imagem), VideoToolbox (decodificação), AVFoundation (gravação)
// e CoreMediaIO (webcam, pela câmera virtual do OBS). O resto do motor é Rust; ver os .rs ao lado.
#import <AVFoundation/AVFoundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreMediaIO/CMIOHardware.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <VideoToolbox/VideoToolbox.h>
#include <fcntl.h>
#include <stdatomic.h>
#include <sys/file.h>

#pragma clang diagnostic ignored "-Wunused-parameter" // assinaturas de retorno da Apple

static void put(char *out, NSString *text) { if (out) strlcpy(out, text.UTF8String ?: "erro", 512); }

void fg_release(void *p) { if (p) CFRelease(p); }

// ---------------------------------------------------------------- Metal

@interface FGGpu : NSObject {
  @public
    id<MTLDevice> dev;
    id<MTLCommandQueue> queue;
    id<MTLRenderPipelineState> develop, luma, chroma;
    id<MTLSamplerState> linear, trilinear;
    CVMetalTextureCacheRef cache;
    CVMetalTextureRef keep[2];
    id<MTLTexture> mem[2], input[2], images[3], planes[2][2], curves, none2, none3;
    id<MTLBuffer> back[2];
    BOOL failed;
}
@end
@implementation FGGpu
- (void)dealloc {
    for (int i = 0; i < 2; i++) if (keep[i]) CFRelease(keep[i]);
    if (cache) CFRelease(cache);
}
@end

static id<MTLTexture> texture(FGGpu *g, MTLPixelFormat f, NSUInteger w, NSUInteger h, MTLTextureUsage usage, BOOL mips, BOOL shared) {
    MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f width:w height:h mipmapped:mips];
    if (mips) d.mipmapLevelCount = MIN((NSUInteger)4, d.mipmapLevelCount);
    d.usage = usage;
    d.storageMode = !shared ? MTLStorageModePrivate : g->dev.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
    return [g->dev newTextureWithDescriptor:d];
}

static id<MTLTexture> cube(FGGpu *g, const uint16_t *half, uint32_t n) {
    MTLTextureDescriptor *d = [MTLTextureDescriptor new];
    d.textureType = MTLTextureType3D;
    d.pixelFormat = MTLPixelFormatRGBA16Float;
    d.width = d.height = d.depth = n;
    d.storageMode = g->dev.hasUnifiedMemory ? MTLStorageModeShared : MTLStorageModeManaged;
    id<MTLTexture> t = [g->dev newTextureWithDescriptor:d];
    [t replaceRegion:MTLRegionMake3D(0, 0, 0, n, n, n) mipmapLevel:0 slice:0 withBytes:half bytesPerRow:n * 8 bytesPerImage:n * n * 8];
    return t;
}

void *fg_gpu_new(const char *const src[4], char *name, char *err) {
    @autoreleasepool {
        FGGpu *g = [FGGpu new];
        g->dev = MTLCreateSystemDefaultDevice();
        if (!g->dev) { put(err, @"este Mac não tem Metal"); return NULL; }
        g->queue = [g->dev newCommandQueue];
        NSString *const names[4] = {@"vs_main", @"ps_develop", @"ps_y", @"ps_uv"};
        id<MTLFunction> f[4];
        MTLCompileOptions *o = [MTLCompileOptions new];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        o.fastMathEnabled = NO; // mesmos números do Direct3D
#pragma clang diagnostic pop
        for (int i = 0; i < 4; i++) {
            NSError *e = nil;
            id<MTLLibrary> lib = [g->dev newLibraryWithSource:@(src[i]) options:o error:&e];
            f[i] = [lib newFunctionWithName:names[i]];
            if (!f[i]) { put(err, [NSString stringWithFormat:@"shader %@: %@", names[i], e.localizedDescription]); return NULL; }
        }
        const MTLPixelFormat out[4] = {0, MTLPixelFormatRGBA16Float, MTLPixelFormatR8Unorm, MTLPixelFormatRG8Unorm};
        id<MTLRenderPipelineState> p[4];
        for (int i = 1; i < 4; i++) {
            MTLRenderPipelineDescriptor *d = [MTLRenderPipelineDescriptor new];
            d.vertexFunction = f[0];
            d.fragmentFunction = f[i];
            d.colorAttachments[0].pixelFormat = out[i];
            NSError *e = nil;
            p[i] = [g->dev newRenderPipelineStateWithDescriptor:d error:&e];
            if (!p[i]) { put(err, e.localizedDescription); return NULL; }
        }
        g->develop = p[1]; g->luma = p[2]; g->chroma = p[3];
        MTLSamplerDescriptor *s = [MTLSamplerDescriptor new];
        s.minFilter = s.magFilter = MTLSamplerMinMagFilterLinear;
        s.sAddressMode = s.tAddressMode = s.rAddressMode = MTLSamplerAddressModeClampToEdge;
        g->linear = [g->dev newSamplerStateWithDescriptor:s];
        s.mipFilter = MTLSamplerMipFilterLinear;
        g->trilinear = [g->dev newSamplerStateWithDescriptor:s];
        const uint16_t zero[32] = {0};
        g->none3 = cube(g, zero, 2);
        g->none2 = texture(g, MTLPixelFormatRGBA16Float, 1, 1, MTLTextureUsageShaderRead, NO, YES);
        [g->none2 replaceRegion:MTLRegionMake2D(0, 0, 1, 1) mipmapLevel:0 withBytes:zero bytesPerRow:8];
        CVMetalTextureCacheCreate(NULL, NULL, g->dev, NULL, &g->cache);
        put(name, g->dev.name);
        return (void *)CFBridgingRetain(g);
    }
}

bool fg_gpu_failed(void *p) { return ((__bridge FGGpu *)p)->failed; }

void *fg_lut(void *p, const uint16_t *half, uint32_t n) {
    @autoreleasepool { return (void *)CFBridgingRetain(cube((__bridge FGGpu *)p, half, n)); }
}

void fg_curves(void *p, const float *rgba) {
    @autoreleasepool {
        FGGpu *g = (__bridge FGGpu *)p;
        // Nem toda GPU filtra float de 32 bits: nelas a curva vai em 16.
        BOOL wide = g->dev.supports32BitFloatFiltering;
        g->curves = texture(g, wide ? MTLPixelFormatRGBA32Float : MTLPixelFormatRGBA16Float, 1024, 1, MTLTextureUsageShaderRead, NO, YES);
        if (wide) {
            [g->curves replaceRegion:MTLRegionMake2D(0, 0, 1024, 1) mipmapLevel:0 withBytes:rgba bytesPerRow:1024 * 16];
        } else {
            NSMutableData *half = [NSMutableData dataWithLength:4096 * 2];
            __fp16 *h = half.mutableBytes;
            for (int i = 0; i < 4096; i++) h[i] = (__fp16)rgba[i];
            [g->curves replaceRegion:MTLRegionMake2D(0, 0, 1024, 1) mipmapLevel:0 withBytes:h bytesPerRow:1024 * 8];
        }
    }
}

void fg_upload_memory(void *p, const uint8_t *data, uint32_t w, uint32_t h, bool ten) {
    @autoreleasepool {
        FGGpu *g = (__bridge FGGpu *)p;
        MTLPixelFormat fy = ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm, fc = ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm;
        if (g->mem[0].width != w || g->mem[0].height != h || g->mem[0].pixelFormat != fy) {
            g->mem[0] = texture(g, fy, w, h, MTLTextureUsageShaderRead, NO, YES);
            g->mem[1] = texture(g, fc, w / 2, h / 2, MTLTextureUsageShaderRead, NO, YES);
        }
        NSUInteger pitch = w * (ten ? 2 : 1);
        [g->mem[0] replaceRegion:MTLRegionMake2D(0, 0, w, h) mipmapLevel:0 withBytes:data bytesPerRow:pitch];
        [g->mem[1] replaceRegion:MTLRegionMake2D(0, 0, w / 2, h / 2) mipmapLevel:0 withBytes:data + pitch * h bytesPerRow:pitch];
        g->input[0] = g->mem[0];
        g->input[1] = g->mem[1];
    }
}

/// Usa o quadro do decoder direto na GPU, sem cópia.
int fg_upload_picture(void *p, CVPixelBufferRef b, bool ten) {
    @autoreleasepool {
        FGGpu *g = (__bridge FGGpu *)p;
        for (int i = 0; i < 2; i++) {
            CVMetalTextureRef t = NULL;
            MTLPixelFormat f = i ? (ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm) : (ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm);
            CVReturn r = CVMetalTextureCacheCreateTextureFromImage(NULL, g->cache, b, NULL, f, CVPixelBufferGetWidthOfPlane(b, i), CVPixelBufferGetHeightOfPlane(b, i), i, &t);
            if (r != kCVReturnSuccess) return r;
            if (g->keep[i]) CFRelease(g->keep[i]);
            g->keep[i] = t;
            g->input[i] = CVMetalTextureGetTexture(t);
        }
        CVMetalTextureCacheFlush(g->cache, 0);
        return 0;
    }
}

static id<MTLRenderCommandEncoder> begin(id<MTLCommandBuffer> cb, id<MTLRenderPipelineState> state, id<MTLTexture> target) {
    MTLRenderPassDescriptor *d = [MTLRenderPassDescriptor renderPassDescriptor];
    d.colorAttachments[0].texture = target;
    d.colorAttachments[0].loadAction = MTLLoadActionDontCare;
    d.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e = [cb renderCommandEncoderWithDescriptor:d];
    [e setRenderPipelineState:state];
    return e;
}

void fg_develop(void *p, int slot, uint32_t w, uint32_t h, const float *params, size_t bytes, bool curves, void *tech, void *look) {
    @autoreleasepool {
        FGGpu *g = (__bridge FGGpu *)p;
        if (g->images[slot].width != w || g->images[slot].height != h)
            g->images[slot] = texture(g, MTLPixelFormatRGBA16Float, w, h, MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead, YES, NO);
        id<MTLCommandBuffer> cb = [g->queue commandBuffer];
        id<MTLRenderCommandEncoder> e = begin(cb, g->develop, g->images[slot]);
        [e setFragmentBytes:params length:bytes atIndex:0];
        [e setFragmentTexture:g->input[0] atIndex:0];
        [e setFragmentTexture:g->input[1] atIndex:1];
        [e setFragmentTexture:curves ? g->curves : g->none2 atIndex:2];
        [e setFragmentTexture:tech ? (__bridge id<MTLTexture>)tech : g->none3 atIndex:3];
        [e setFragmentTexture:look ? (__bridge id<MTLTexture>)look : g->none3 atIndex:4];
        [e setFragmentSamplerState:g->linear atIndex:0];
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [e endEncoding];
        [cb commit];
    }
}

/// NV12 compacto em `out`. Espera a GPU: na volta, tudo o que foi enviado antes também terminou.
int fg_read(void *p, int slot, float compare, bool comparing, int dest, uint32_t w, uint32_t h, uint8_t *out, char *err) {
    @autoreleasepool {
        FGGpu *g = (__bridge FGGpu *)p;
        id<MTLTexture> a = g->images[slot], b = comparing && g->images[2] ? g->images[2] : a;
        size_t bytes = (size_t)w * h * 3 / 2;
        if (g->planes[dest][0].width != w || g->planes[dest][0].height != h) {
            g->planes[dest][0] = texture(g, MTLPixelFormatR8Unorm, w, h, MTLTextureUsageRenderTarget, NO, NO);
            g->planes[dest][1] = texture(g, MTLPixelFormatRG8Unorm, w / 2, h / 2, MTLTextureUsageRenderTarget, NO, NO);
            g->back[dest] = [g->dev newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        }
        float lod = MAX(0.0f, log2f((float)a.width / w));
        id<MTLCommandBuffer> cb = [g->queue commandBuffer];
        if (lod > 0 && a.mipmapLevelCount > 1) {
            id<MTLBlitCommandEncoder> m = [cb blitCommandEncoder];
            [m generateMipmapsForTexture:a];
            if (b != a) [m generateMipmapsForTexture:b];
            [m endEncoding];
        }
        const float split[4] = {comparing ? compare : 0, lod, 0, 0};
        for (int i = 0; i < 2; i++) {
            id<MTLRenderCommandEncoder> e = begin(cb, i ? g->chroma : g->luma, g->planes[dest][i]);
            [e setFragmentBytes:split length:sizeof split atIndex:1];
            [e setFragmentTexture:a atIndex:0];
            [e setFragmentTexture:b atIndex:1];
            [e setFragmentSamplerState:g->trilinear atIndex:1];
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            [e endEncoding];
        }
        id<MTLBlitCommandEncoder> c = [cb blitCommandEncoder];
        for (int i = 0; i < 2; i++)
            [c copyFromTexture:g->planes[dest][i] sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(i ? w / 2 : w, i ? h / 2 : h, 1)
                      toBuffer:g->back[dest] destinationOffset:i ? (NSUInteger)w * h : 0 destinationBytesPerRow:w destinationBytesPerImage:i ? (NSUInteger)w * h / 2 : (NSUInteger)w * h];
        [c endEncoding];
        [cb commit];
        [cb waitUntilCompleted];
        if (cb.status == MTLCommandBufferStatusError) {
            g->failed = YES;
            put(err, cb.error.localizedDescription);
            return -1;
        }
        memcpy(out, g->back[dest].contents, bytes);
        return 0;
    }
}

// ---------------------------------------------------------------- VideoToolbox

@interface FGDecoder : NSObject {
  @public
    CMVideoFormatDescriptionRef format;
    VTDecompressionSessionRef session;
}
@end
@implementation FGDecoder
- (void)dealloc {
    if (session) { VTDecompressionSessionInvalidate(session); CFRelease(session); }
    if (format) CFRelease(format);
}
@end

void *fg_decoder_new(bool hevc, const uint8_t *const *sets, const size_t *sizes, size_t count, bool ten, int *status) {
    @autoreleasepool {
        FGDecoder *d = [FGDecoder new];
        *status = hevc ? CMVideoFormatDescriptionCreateFromHEVCParameterSets(NULL, count, sets, sizes, 4, NULL, &d->format)
                       : CMVideoFormatDescriptionCreateFromH264ParameterSets(NULL, count, sets, sizes, 4, &d->format);
        if (*status) return NULL;
        // Mesma faixa do sinal: o shader espera as amostras como o celular mandou, sem conversão.
        BOOL full = CMFormatDescriptionGetExtension(d->format, kCMFormatDescriptionExtension_FullRangeVideo) == kCFBooleanTrue;
        OSType f = ten ? (full ? kCVPixelFormatType_420YpCbCr10BiPlanarFullRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange)
                       : (full ? kCVPixelFormatType_420YpCbCr8BiPlanarFullRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        NSDictionary *out = @{(id)kCVPixelBufferPixelFormatTypeKey : @(f), (id)kCVPixelBufferMetalCompatibilityKey : @YES, (id)kCVPixelBufferIOSurfacePropertiesKey : @{}};
        *status = VTDecompressionSessionCreate(NULL, d->format, NULL, (__bridge CFDictionaryRef)out, NULL, &d->session);
        if (*status) return NULL;
        VTSessionSetProperty(d->session, kVTDecompressionPropertyKey_RealTime, kCFBooleanTrue);
        return (void *)CFBridgingRetain(d);
    }
}

bool fg_decoder_hardware(void *p) {
    CFBooleanRef on = NULL;
    VTSessionCopyProperty(((__bridge FGDecoder *)p)->session, kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder, NULL, &on);
    bool yes = on == kCFBooleanTrue;
    if (on) CFRelease(on);
    return yes;
}

/// Um quadro com tamanhos de 4 bytes na frente de cada NAL. `out` recebe a imagem (ou NULL) e passa a ser de quem chamou.
int fg_decode(void *p, const uint8_t *data, size_t size, int64_t pts, CVPixelBufferRef *out) {
    @autoreleasepool {
        FGDecoder *d = (__bridge FGDecoder *)p;
        *out = NULL;
        CMBlockBufferRef block = NULL;
        OSStatus r = CMBlockBufferCreateWithMemoryBlock(NULL, NULL, size, NULL, NULL, 0, size, kCMBlockBufferAssureMemoryNowFlag, &block);
        if (r) return r;
        CMBlockBufferReplaceDataBytes(data, block, 0, size);
        CMSampleTimingInfo t = {kCMTimeInvalid, CMTimeMake(pts, 1000000), kCMTimeInvalid};
        CMSampleBufferRef sample = NULL;
        r = CMSampleBufferCreateReady(NULL, block, d->format, 1, 1, &t, 1, &size, &sample);
        CFRelease(block);
        if (r) return r;
        __block CVPixelBufferRef got = NULL;
        __block OSStatus inner = 0;
        // Sem o modo assíncrono, a resposta chega antes de a chamada voltar.
        r = VTDecompressionSessionDecodeFrameWithOutputHandler(d->session, sample, 0, NULL, ^(OSStatus s, VTDecodeInfoFlags f, CVImageBufferRef image, CMTime a, CMTime b) {
          inner = s;
          if (image && !got) got = (CVPixelBufferRef)CFRetain(image);
        });
        CFRelease(sample);
        if (r || inner) { if (got) CFRelease(got); return r ?: inner; }
        *out = got;
        return 0;
    }
}

// ---------------------------------------------------------------- Quadros NV12 em CVPixelBuffer

static CVPixelBufferRef nv12(CVPixelBufferPoolRef pool, const uint8_t *data, size_t w, size_t h) {
    CVPixelBufferRef b = NULL;
    if (!pool || CVPixelBufferPoolCreatePixelBuffer(NULL, pool, &b)) return NULL;
    CVPixelBufferLockBaseAddress(b, 0);
    for (int i = 0; i < 2; i++) {
        uint8_t *dst = CVPixelBufferGetBaseAddressOfPlane(b, i);
        size_t pitch = CVPixelBufferGetBytesPerRowOfPlane(b, i);
        for (size_t y = 0; y < (i ? h / 2 : h); y++, data += w) memcpy(dst + y * pitch, data, w);
    }
    CVPixelBufferUnlockBaseAddress(b, 0);
    CVBufferSetAttachment(b, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(b, kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2, kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(b, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2, kCVAttachmentMode_ShouldPropagate);
    return b;
}

static CVPixelBufferPoolRef pool(OSType format, size_t w, size_t h) {
    CVPixelBufferPoolRef p = NULL;
    NSDictionary *a = @{(id)kCVPixelBufferPixelFormatTypeKey : @(format), (id)kCVPixelBufferWidthKey : @(w), (id)kCVPixelBufferHeightKey : @(h), (id)kCVPixelBufferIOSurfacePropertiesKey : @{}};
    CVPixelBufferPoolCreate(NULL, NULL, (__bridge CFDictionaryRef)a, &p);
    return p;
}

// ---------------------------------------------------------------- Gravação

@interface FGWriter : NSObject {
  @public
    AVAssetWriter *writer;
    AVAssetWriterInput *input;
    AVAssetWriterInputPixelBufferAdaptor *adaptor;
    size_t w, h;
}
@end
@implementation FGWriter
@end

void *fg_writer_new(const char *path, uint32_t w, uint32_t h, uint32_t fps, bool hevc, uint32_t bitrate, char *err) {
    @autoreleasepool {
        FGWriter *r = [FGWriter new];
        r->w = w; r->h = h;
        NSURL *url = [NSURL fileURLWithPath:@(path)];
        NSError *e = nil;
        r->writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeMPEG4 error:&e];
        if (!r->writer) { put(err, e.localizedDescription); return NULL; }
        NSDictionary *s = @{
            AVVideoCodecKey : hevc ? AVVideoCodecTypeHEVC : AVVideoCodecTypeH264, AVVideoWidthKey : @(w), AVVideoHeightKey : @(h),
            AVVideoColorPropertiesKey : @{AVVideoColorPrimariesKey : AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey : AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrixKey : AVVideoYCbCrMatrix_ITU_R_709_2},
            AVVideoCompressionPropertiesKey : @{AVVideoAverageBitRateKey : @(bitrate), AVVideoExpectedSourceFrameRateKey : @(fps), AVVideoMaxKeyFrameIntervalDurationKey : @2},
        };
        if (![r->writer canApplyOutputSettings:s forMediaType:AVMediaTypeVideo]) { put(err, @"formato não aceito"); return NULL; }
        r->input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:s];
        r->input.expectsMediaDataInRealTime = YES;
        r->adaptor = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:r->input
            sourcePixelBufferAttributes:@{(id)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange), (id)kCVPixelBufferWidthKey : @(w), (id)kCVPixelBufferHeightKey : @(h)}];
        [r->writer addInput:r->input];
        if (![r->writer startWriting]) {
            put(err, r->writer.error.localizedDescription);
            [NSFileManager.defaultManager removeItemAtURL:url error:nil];
            return NULL;
        }
        [r->writer startSessionAtSourceTime:kCMTimeZero];
        return (void *)CFBridgingRetain(r);
    }
}

int fg_writer_push(void *p, const uint8_t *data, int64_t us, char *err) {
    @autoreleasepool {
        FGWriter *r = (__bridge FGWriter *)p;
        while (!r->input.readyForMoreMediaData && r->writer.status == AVAssetWriterStatusWriting) usleep(1000);
        CVPixelBufferRef b = nv12(r->adaptor.pixelBufferPool, data, r->w, r->h);
        BOOL ok = b && [r->adaptor appendPixelBuffer:b withPresentationTime:CMTimeMake(us, 1000000)];
        if (b) CFRelease(b);
        if (!ok) put(err, r->writer.error.localizedDescription ?: @"sem memória");
        return ok ? 0 : -1;
    }
}

int fg_writer_finish(void *p, char *err) {
    @autoreleasepool {
        FGWriter *r = CFBridgingRelease(p);
        if (r->writer.status == AVAssetWriterStatusWriting) {
            [r->input markAsFinished];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            [r->writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
            dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
        }
        if (r->writer.status == AVAssetWriterStatusCompleted) return 0;
        put(err, r->writer.error.localizedDescription ?: @"interrompida");
        return -1;
    }
}

// ---------------------------------------------------------------- Webcam: câmera virtual do OBS

// Uma extensão de câmera própria exige assinatura paga da Apple. A do OBS tem uma entrada pública:
// qualquer app pode mandar quadros para ela, com o OBS fechado.
static NSString *const OBS = @"7626645E-4425-469E-9D8B-97E0FA59AC75";
enum { CAM_W = 1920, CAM_H = 1080 };
/// 0 parada, 1 enviando, 2 câmera do OBS ausente, 3 sem permissão, 4 recusada pelo sistema
static atomic_int camera_state;

static CMIOObjectPropertyAddress address(CMIOObjectPropertySelector s) {
    return (CMIOObjectPropertyAddress){s, kCMIOObjectPropertyScopeGlobal, kCMIOObjectPropertyElementMain};
}

static NSData *property(CMIOObjectID object, CMIOObjectPropertySelector s) {
    CMIOObjectPropertyAddress a = address(s);
    UInt32 size = 0, used = 0;
    if (CMIOObjectGetPropertyDataSize(object, &a, 0, NULL, &size) || !size) return nil;
    NSMutableData *d = [NSMutableData dataWithLength:size];
    return CMIOObjectGetPropertyData(object, &a, 0, NULL, size, &used, d.mutableBytes) ? nil : d;
}

static CMIODeviceID obs_device(void) {
    NSData *all = property(kCMIOObjectSystemObject, kCMIOHardwarePropertyDevices);
    const CMIODeviceID *ids = all.bytes;
    for (NSUInteger i = 0; i < all.length / sizeof *ids; i++) {
        CMIOObjectPropertyAddress a = address(kCMIODevicePropertyDeviceUID);
        CFStringRef uid = NULL;
        UInt32 used = 0;
        if (CMIOObjectGetPropertyData(ids[i], &a, 0, NULL, sizeof uid, &used, &uid) || !uid) continue;
        if ([CFBridgingRelease(uid) caseInsensitiveCompare:OBS] == NSOrderedSame) return ids[i];
    }
    return 0;
}

bool fg_camera_present(void) { @autoreleasepool { return obs_device() != 0; } }
int fg_camera_state(void) { return atomic_load(&camera_state); }

@interface FGCamera : NSObject {
  @public
    dispatch_queue_t work;
    atomic_int busy;
    CMIODeviceID device;
    CMIOStreamID sink;
    CMSimpleQueueRef queue;
    CMFormatDescriptionRef format;
    CVPixelBufferPoolRef in, out;
    VTPixelTransferSessionRef transfer;
    size_t w, h;
    int stuck;
    OSStatus failed;
    CFAbsoluteTime again;
    id<NSObject> awake;
    int lock;
}
@end
@implementation FGCamera
@end

static void altered(CMIOStreamID s, void *token, void *ref) {}

static void camera_close(FGCamera *c) {
    if (c->sink) CMIODeviceStopStream(c->device, c->sink);
    if (c->queue) CFRelease(c->queue);
    c->queue = NULL;
    c->sink = 0;
    c->stuck = 0;
}

static BOOL camera_open(FGCamera *c) {
    if (c->queue) return YES;
    CFAbsoluteTime now = CFAbsoluteTimeGetCurrent();
    if (now < c->again) return NO;
    c->again = now + 2;
    c->device = obs_device();
    if (!c->device) { atomic_store(&camera_state, 2); return NO; }
    // O segundo fluxo é a entrada; o primeiro é o que os outros apps veem.
    NSData *streams = property(c->device, kCMIODevicePropertyStreams);
    if (streams.length < 2 * sizeof(CMIOStreamID)) { atomic_store(&camera_state, 4); return NO; }
    CMIOStreamID sink = ((const CMIOStreamID *)streams.bytes)[1];
    OSStatus r = CMIOStreamCopyBufferQueue(sink, altered, NULL, &c->queue);
    if (!r) r = CMIODeviceStartStream(c->device, sink);
    if (r || !c->queue) {
        if (c->queue) CFRelease(c->queue);
        c->queue = NULL;
        AVAuthorizationStatus s = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
        if (s == AVAuthorizationStatusNotDetermined) [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL ok) {}];
        atomic_store(&camera_state, s == AVAuthorizationStatusAuthorized ? 4 : 3);
        NSLog(@"Fotograma: câmera do OBS recusou a entrada (%d, permissão %ld)", (int)r, (long)s);
        return NO;
    }
    c->sink = sink;
    NSLog(@"Fotograma: enviando para a câmera do OBS");
    return YES;
}

static void camera_send(FGCamera *c, CVPixelBufferRef src) {
    if (!camera_open(c)) return;
    if (CMSimpleQueueGetCount(c->queue) >= CMSimpleQueueGetCapacity(c->queue)) {
        // A extensão parou de ler (OBS atualizado, por exemplo): refaz a ligação.
        if (++c->stuck > 60) {
            NSLog(@"Fotograma: a câmera do OBS parou de ler; religando");
            camera_close(c);
        }
        return;
    }
    c->stuck = 0;
    CVPixelBufferRef dst = NULL;
    if (CVPixelBufferPoolCreatePixelBuffer(NULL, c->out, &dst)) return;
    OSStatus r = VTPixelTransferSessionTransferImage(c->transfer, src, dst);
    CMSampleBufferRef sample = NULL;
    CMSampleTimingInfo t = {CMTimeMake(1, 60), CMClockGetTime(CMClockGetHostTimeClock()), kCMTimeInvalid};
    // A descrição precisa casar com o quadro, inclusive nas marcas de cor que a conversão anexa.
    if (!r && (!c->format || !CMVideoFormatDescriptionMatchesImageBuffer(c->format, dst))) {
        if (c->format) CFRelease(c->format);
        c->format = NULL;
        r = CMVideoFormatDescriptionCreateForImageBuffer(NULL, dst, &c->format);
    }
    if (!r) r = CMSampleBufferCreateReadyWithImageBuffer(NULL, dst, c->format, &t, &sample);
    CFRelease(dst);
    if (r) {
        if (r != c->failed) NSLog(@"Fotograma: falha ao preparar o quadro da webcam (%d)", (int)r);
        c->failed = r;
        return;
    }
    if (CMSimpleQueueEnqueue(c->queue, sample)) CFRelease(sample); // aceito, passa a ser da fila
    else atomic_store(&camera_state, 1);
}

/// NULL quando outro Fotograma já está aberto.
void *fg_camera_new(const char *lock) {
    @autoreleasepool {
        int fd = open(lock, O_CREAT | O_RDWR | O_CLOEXEC, 0600);
        if (fd >= 0 && flock(fd, LOCK_EX | LOCK_NB)) { close(fd); return NULL; }
        FGCamera *c = [FGCamera new];
        c->lock = fd;
        c->work = dispatch_queue_create("fotograma.webcam", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
        c->out = pool(kCVPixelFormatType_32BGRA, CAM_W, CAM_H);
        VTPixelTransferSessionCreate(NULL, &c->transfer);
        VTSessionSetProperty(c->transfer, kVTPixelTransferPropertyKey_ScalingMode, kVTScalingMode_Letterbox);
        VTSessionSetProperty(c->transfer, kVTPixelTransferPropertyKey_RealTime, kCFBooleanTrue);
        // Com a janela escondida o App Nap pararia a webcam no meio da chamada.
        c->awake = [NSProcessInfo.processInfo beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical reason:@"Webcam ao vivo"];
        return (void *)CFBridgingRetain(c);
    }
}

void fg_camera_push(void *p, const uint8_t *data, uint32_t w, uint32_t h) {
    @autoreleasepool {
        FGCamera *c = (__bridge FGCamera *)p;
        if (atomic_load(&c->busy) >= 2) return; // atrasada: melhor pular do que acumular
        if (c->w != w || c->h != h) {
            if (c->in) CFRelease(c->in);
            c->in = pool(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, w, h);
            c->w = w; c->h = h;
        }
        CVPixelBufferRef b = nv12(c->in, data, w, h);
        if (!b) return;
        atomic_fetch_add(&c->busy, 1);
        dispatch_async(c->work, ^{
          @autoreleasepool { camera_send(c, b); }
          CFRelease(b);
          atomic_fetch_sub(&c->busy, 1);
        });
    }
}

/// Para de enviar: os apps passam a ver a tela de espera do OBS.
void fg_camera_clear(void *p) {
    FGCamera *c = (__bridge FGCamera *)p;
    dispatch_sync(c->work, ^{ camera_close(c); c->again = 0; });
    atomic_store(&camera_state, 0);
}

void fg_camera_free(void *p) {
    fg_camera_clear(p);
    FGCamera *c = CFBridgingRelease(p);
    [NSProcessInfo.processInfo endActivity:c->awake];
    if (c->lock >= 0) close(c->lock);
    if (c->in) CFRelease(c->in);
    CFRelease(c->out);
    if (c->format) CFRelease(c->format);
    CFRelease(c->transfer);
}

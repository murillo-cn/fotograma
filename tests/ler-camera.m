// Lê uma webcam do macOS como o Meet e o Zoom fazem (AVCaptureSession) e escreve quadros RGB24 na saída.
// clang -fobjc-arc -framework Foundation -framework AVFoundation -framework CoreMedia -framework CoreVideo \
//   -framework VideoToolbox -framework CoreGraphics tests/ler-camera.m -o ler-camera
// ler-camera <nome> <quadros> <largura> <altura> [bgr0|nv12|uyvy422]
#import <AVFoundation/AVFoundation.h>
#import <VideoToolbox/VideoToolbox.h>

@interface Leitor : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate> {
  @public
    int quadros, total;
    size_t w, h;
    dispatch_semaphore_t fim;
}
@end
@implementation Leitor
- (void)captureOutput:(AVCaptureOutput *)o didOutputSampleBuffer:(CMSampleBufferRef)s fromConnection:(AVCaptureConnection *)c {
    CVPixelBufferRef b = CMSampleBufferGetImageBuffer(s);
    if (!b || quadros >= total) return;
    if (!quadros) fprintf(stderr, "primeiro quadro: %zux%zu %08x\n", CVPixelBufferGetWidth(b), CVPixelBufferGetHeight(b), CVPixelBufferGetPixelFormatType(b));
    CGImageRef img = NULL;
    OSStatus r = VTCreateCGImageFromCVPixelBuffer(b, NULL, &img);
    if (r || !img) { fprintf(stderr, "conversão falhou: %d\n", (int)r); return; }
    NSMutableData *rgba = [NSMutableData dataWithLength:w * h * 4];
    CGColorSpaceRef cs = CGImageGetColorSpace(img);
    CGColorSpaceRef rgb = cs && CGColorSpaceGetModel(cs) == kCGColorSpaceModelRGB ? CGColorSpaceRetain(cs) : CGColorSpaceCreateDeviceRGB();
    CGContextRef g = CGBitmapContextCreate(rgba.mutableBytes, w, h, 8, w * 4, rgb, (CGBitmapInfo)kCGImageAlphaNoneSkipLast); // mesmo espaço: sem conversão de cor
    CGContextDrawImage(g, CGRectMake(0, 0, w, h), img);
    CGContextRelease(g); CGColorSpaceRelease(rgb); CGImageRelease(img);
    NSMutableData *out = [NSMutableData dataWithLength:w * h * 3];
    const uint8_t *p = rgba.bytes; uint8_t *q = out.mutableBytes;
    for (size_t i = 0; i < w * h; i++) { q[i * 3] = p[i * 4]; q[i * 3 + 1] = p[i * 4 + 1]; q[i * 3 + 2] = p[i * 4 + 2]; }
    fwrite(out.bytes, 1, out.length, stdout);
    if (++quadros == total) dispatch_semaphore_signal(fim);
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 5) return 2;
        fprintf(stderr, "permissão de câmera: %ld\n", (long)[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo]);
        AVCaptureDevice *d = nil;
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        for (AVCaptureDevice *x in [AVCaptureDevice devicesWithMediaType:AVMediaTypeVideo]) if ([x.localizedName isEqualToString:@(argv[1])]) d = x;
        if (!d) { fprintf(stderr, "câmera não encontrada\n"); return 3; }
        NSError *e = nil;
        AVCaptureDeviceInput *in = [AVCaptureDeviceInput deviceInputWithDevice:d error:&e];
        if (!in) { fprintf(stderr, "entrada recusada: %s\n", e.description.UTF8String); return 4; }
        NSString *f = argc > 5 ? @(argv[5]) : @"bgr0";
        OSType t = [f isEqualToString:@"nv12"] ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange : [f isEqualToString:@"uyvy422"] ? kCVPixelFormatType_422YpCbCr8 : kCVPixelFormatType_32BGRA;
        Leitor *l = [Leitor new];
        l->total = atoi(argv[2]); l->w = atoi(argv[3]); l->h = atoi(argv[4]); l->fim = dispatch_semaphore_create(0);
        AVCaptureVideoDataOutput *o = [AVCaptureVideoDataOutput new];
        o.videoSettings = @{(id)kCVPixelBufferPixelFormatTypeKey : @(t)};
        o.alwaysDiscardsLateVideoFrames = YES;
        [o setSampleBufferDelegate:l queue:dispatch_queue_create("leitor", NULL)];
        AVCaptureSession *s = [AVCaptureSession new];
        [NSNotificationCenter.defaultCenter addObserverForName:AVCaptureSessionRuntimeErrorNotification object:s queue:nil usingBlock:^(NSNotification *n) { fprintf(stderr, "sessão: %s\n", [n.userInfo[AVCaptureSessionErrorKey] description].UTF8String); }];
        [s addInput:in]; [s addOutput:o]; [s startRunning];
        long late = dispatch_semaphore_wait(l->fim, dispatch_time(DISPATCH_TIME_NOW, 12 * NSEC_PER_SEC));
        [s stopRunning]; fflush(stdout);
        if (late) fprintf(stderr, "só %d de %d quadros em 12 s\n", l->quadros, l->total);
        return late ? 5 : 0;
    }
}

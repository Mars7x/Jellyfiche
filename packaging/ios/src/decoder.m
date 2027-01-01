// iOS decoding for Jellyfiche's Quick Look. No native preview controller or view.
#import <AVFoundation/AVFoundation.h>
#import <CoreImage/CoreImage.h>
#import <ImageIO/ImageIO.h>
#import <PDFKit/PDFKit.h>
#import <UIKit/UIKit.h>

static NSURL *file(const char *path) {
    return [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
}

// Return page count. Render just the requested page into a bounded bitmap.
NSInteger jf_render(const char *path, const char *destination, NSInteger page) {
    @autoreleasepool {
        UIImage *image = nil;
        NSInteger count = 1;
        if (page >= 0) {
            PDFDocument *pdf = [[PDFDocument alloc] initWithURL:file(path)];
            count = pdf.pageCount;
            if (page >= count || [pdf isLocked]) return 0;
            PDFPage *sheet = [pdf pageAtIndex:page];
            CGRect box = [sheet boundsForBox:kPDFDisplayBoxCropBox];
            CGFloat side = MAX(box.size.width,box.size.height);
            if (!(side>0 && isfinite(side))) return 0;
            CGFloat scale = 2048.0 / side;
            CGSize size = CGSizeMake(box.size.width*scale,box.size.height*scale);
            if (!(size.width>=1 && size.height>=1 && size.width<=2049 && size.height<=2049)) return 0;
            UIGraphicsImageRendererFormat *format = [UIGraphicsImageRendererFormat defaultFormat];
            format.scale = 1;
            format.opaque = YES;
            UIGraphicsImageRenderer *renderer = [[UIGraphicsImageRenderer alloc] initWithSize:size format:format];
            image = [renderer imageWithActions:^(UIGraphicsImageRendererContext *ctx){
                [UIColor.whiteColor setFill];
                [ctx fillRect:(CGRect){CGPointZero,size}];
                CGContextTranslateCTM(ctx.CGContext,0,size.height);
                CGContextScaleCTM(ctx.CGContext,scale,-scale);
                [sheet drawWithBox:kPDFDisplayBoxCropBox toContext:ctx.CGContext];
            }];
        } else {
            CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)file(path),NULL);
            if (!source) return 0;
            NSDictionary *options = @{(__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways:@YES,
                                      (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform:@YES,
                                      (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize:@3072};
            CGImageRef bitmap = CGImageSourceCreateThumbnailAtIndex(source,0,(__bridge CFDictionaryRef)options);
            CFRelease(source);
            if (!bitmap) return 0;
            image = [UIImage imageWithCGImage:bitmap];
            CGImageRelease(bitmap);
        }
        return [UIImagePNGRepresentation(image) writeToURL:file(destination) atomically:YES] ? count : 0;
    }
}

@interface JFPlayback : NSObject
@property(nonatomic,strong) AVPlayer *player;
@property(nonatomic,strong) AVPlayerItemVideoOutput *output;
@property(nonatomic,strong) CIContext *context;
@property(nonatomic) CGAffineTransform transform;
@property(nonatomic) float rate;
@end
@implementation JFPlayback
@end

void *jf_open(const char *path) {
    JFPlayback *session = [JFPlayback new];
    AVPlayerItem *item = [AVPlayerItem playerItemWithURL:file(path)];
    session.output = [[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:nil];
    [item addOutput:session.output];
    session.player = [AVPlayer playerWithPlayerItem:item];
    session.rate=1;
    [session.player play];
    return (__bridge_retained void *)session;
}
void jf_close(void *ptr){
    JFPlayback *session = (__bridge_transfer JFPlayback *)ptr;
    [session.player pause];
}
void jf_rate(void *ptr,float rate) {
    JFPlayback *session = (__bridge JFPlayback *)ptr;
    session.rate = rate;
    if (session.player.rate != 0) session.player.rate = rate;
}
void jf_seek(void *ptr,double time, bool play){
    AVPlayer *player = ((__bridge JFPlayback *)ptr).player;
    if (time>=0) [player seekToTime:CMTimeMakeWithSeconds(time,600) toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero];
    if (play) player.rate = ((__bridge JFPlayback *)ptr).rate; else [player pause];
}
// Pixels belong to the caller. Bound both output dimensions to the supplied edge.
int jf_frame(void *ptr, uint8_t *pixels, int edge, int *width, int *height, double *position, double *duration) {
    @autoreleasepool {
        JFPlayback *s = (__bridge JFPlayback *)ptr;
        AVPlayer *player = s.player;
        if (player.currentItem.status==AVPlayerItemStatusFailed) return -1;
        CMTime time = player.currentTime;
        *position = CMTimeGetSeconds(time);
        *duration = CMTimeGetSeconds(player.currentItem.duration);
        if (![s.output hasNewPixelBufferForItemTime:time]) return 0;
        CVPixelBufferRef buffer = [s.output copyPixelBufferForItemTime:time itemTimeForDisplay:NULL];
        if (!buffer) return 0;
        CIImage *image = [CIImage imageWithCVPixelBuffer:buffer];
        CVPixelBufferRelease(buffer);
        if (!s.context) {
            s.context=[CIContext contextWithOptions:nil];
            AVAssetTrack *track = [player.currentItem.asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
            s.transform = track ? track.preferredTransform : CGAffineTransformIdentity;
        }
        image = [image imageByApplyingTransform:s.transform];
        CGRect box=image.extent;
        CGFloat scale=MIN(1.,edge/MAX(box.size.width,box.size.height));
        image=[image imageByApplyingTransform:CGAffineTransformMakeTranslation(-box.origin.x,-box.origin.y)];
        image=[image imageByApplyingTransform:CGAffineTransformMakeScale(scale,scale)];
        *width=MIN(edge,MAX(1,(int)image.extent.size.width));
        *height=MIN(edge,MAX(1,(int)image.extent.size.height));
        CGColorSpaceRef rgb=CGColorSpaceCreateDeviceRGB();
        [s.context render:image toBitmap:pixels rowBytes:4*(*width) bounds:CGRectMake(0,0,*width,*height) format:kCIFormatBGRA8 colorSpace:rgb];
        CGColorSpaceRelease(rgb);
        return 1;
    }
}

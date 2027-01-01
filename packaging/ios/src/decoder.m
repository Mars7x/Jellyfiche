// iOS decoding for Jellyfiche's Quick Look. No native preview controller or view.
#import <AVFoundation/AVFoundation.h>
#import <CoreImage/CoreImage.h>
#import <ImageIO/ImageIO.h>

#import <UIKit/UIKit.h>

static NSURL *file(const char *path) {
    return [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
}

// ImageIO applies orientation and bounds decoding before allocating the image.
bool jf_render(const char *path, const char *destination, int maxEdge) {
    @autoreleasepool {
        UIImage *image = nil;
        {
            CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)file(path),NULL);
            if (!source) return 0;
            NSDictionary *options = @{(__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways:@YES,
                                      (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform:@YES,
                                      (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize:@(maxEdge)};
            CGImageRef bitmap = CGImageSourceCreateThumbnailAtIndex(source,0,(__bridge CFDictionaryRef)options);
            CFRelease(source);
            if (!bitmap) return 0;
            image = [UIImage imageWithCGImage:bitmap];
            CGImageRelease(bitmap);
        }
        return [UIImagePNGRepresentation(image) writeToURL:file(destination) atomically:YES];
    }
}

// Called on a background worker inside the file coordinator's read scope.
bool jf_poster(const char *path, const char *destination, int edge, double fraction) {
    @autoreleasepool {
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:file(path) options:nil];
        AVAssetImageGenerator *generator = [[AVAssetImageGenerator alloc] initWithAsset:asset];
        generator.appliesPreferredTrackTransform = YES;
        generator.maximumSize = CGSizeMake(edge, edge);
        generator.requestedTimeToleranceBefore = CMTimeMake(1, 10);
        generator.requestedTimeToleranceAfter = CMTimeMake(1, 10);
        CMTime time = fraction > 0 ? CMTimeMultiplyByFloat64(asset.duration, fraction) : kCMTimeZero;
        if (!CMTIME_IS_NUMERIC(time)) return false;
        CGImageRef bitmap = [generator copyCGImageAtTime:time actualTime:NULL error:NULL];
        if (!bitmap) return false;
        UIImage *image = [UIImage imageWithCGImage:bitmap];
        CGImageRelease(bitmap);
        return [UIImagePNGRepresentation(image) writeToURL:file(destination) atomically:YES];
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

// This runs on the metadata worker, before playback reaches the UI.
double jf_metadata(const char *path, int *width, int *height, double *fps, bool *audio) {
    @autoreleasepool {
        AVURLAsset *asset=[AVURLAsset URLAssetWithURL:file(path) options:nil];
        AVAssetTrack *track=[asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
        if (track) {
            CGSize size=CGSizeApplyAffineTransform(track.naturalSize,track.preferredTransform);
            *width=(int)fabs(size.width);
            *height=(int)fabs(size.height);
            *fps=track.nominalFrameRate;
        }
        *audio=[asset tracksWithMediaType:AVMediaTypeAudio].count>0;
        return CMTimeGetSeconds(asset.duration);
    }
}
void jf_mute(void *ptr,bool mute){
    JFPlayback *session=(__bridge JFPlayback *)ptr;
    session.player.muted=mute;
}
void *jf_open(const char *path) {
    JFPlayback *session = [JFPlayback new];
    AVPlayerItem *item = [AVPlayerItem playerItemWithURL:file(path)];
    session.output = [[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:nil];
    [item addOutput:session.output];
    session.player = [AVPlayer playerWithPlayerItem:item];
    session.rate=1;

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

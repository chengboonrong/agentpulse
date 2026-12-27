#import <UIKit/UIKit.h>

#if DEBUG && TARGET_OS_SIMULATOR
// The test requests one fresh sample at a time in this launch's private file.
// The foreground scene, unlike the device, may still be completing a rotation.
static NSString *orientation(void) {
    UIWindowScene *active = nil;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (scene.activationState != UISceneActivationStateForegroundActive ||
            ![scene isKindOfClass:UIWindowScene.class]) continue;
        if (active) return @"ambiguous";
        active = (UIWindowScene *)scene;
    }
    if (!active) return @"unknown";
    switch (active.effectiveGeometry.interfaceOrientation) {
        case UIInterfaceOrientationPortrait: return @"portrait";
        case UIInterfaceOrientationPortraitUpsideDown: return @"upside-down";
        case UIInterfaceOrientationLandscapeLeft:
        case UIInterfaceOrientationLandscapeRight: return @"landscape";
        default: return @"unknown";
    }
}

__attribute__((constructor)) static void observeOrientation(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NSString *key = [NSUserDefaults.standardUserDefaults stringForKey:@"AgentPulseOrientation"];
        if (!key || ![[NSUUID alloc] initWithUUIDString:key]) return;
        NSString *path = [[NSHomeDirectory() stringByAppendingPathComponent:@"tmp"] stringByAppendingPathComponent:key];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:300];
        [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *timer) {
            if (deadline.timeIntervalSinceNow <= 0) { [timer invalidate]; return; }
            NSString *request = [NSString stringWithContentsOfFile:path encoding:NSUTF8StringEncoding error:nil];
            if ([request isEqualToString:@"?"]) {
                [orientation() writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil];
            } else if ([request isEqualToString:@"done"]) {
                [timer invalidate];
            }
        }];
    });
}
#endif

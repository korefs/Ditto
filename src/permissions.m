// Called on the main thread. Probing access must never open a system dialog.
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>

bool ditto_microphone_allowed(void) {
    return [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] == AVAuthorizationStatusAuthorized;
}

bool ditto_request_microphone(void) {
    if (![[NSBundle mainBundle] objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"] ||
        [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] != AVAuthorizationStatusNotDetermined)
        return false;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) { (void)granted; }];
    return true;
}

bool ditto_input_allowed(void) {
    if (@available(macOS 10.15, *)) return CGPreflightListenEventAccess();
    return true;
}

bool ditto_accessibility_allowed(void) {
    return AXIsProcessTrusted();
}

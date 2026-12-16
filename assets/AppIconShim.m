// The native app owns the icon. The embedded station pages never receive this capability.
#import "AppIconShim.h"
#import <TargetConditionals.h>
#import <objc/runtime.h>
#if TARGET_OS_IOS
#import <UIKit/UIKit.h>
#else
#import <AppKit/AppKit.h>
#endif

typedef void (^GS26IconReply)(id, NSString *);
static NSString *const GS26PrimaryIcon = @"station";
static NSString *const GS26IconHandlerName = @"gs26AppIcon";

static BOOL GS26AppDocument(NSURL *url) {
    return [url.scheme isEqualToString:@"dioxus"] && [url.host isEqualToString:@"index.html"]
        && url.port == nil && url.user == nil && url.password == nil;
}

static BOOL GS26IconIdentifier(id value) {
    if (![value isKindOfClass:NSString.class] || [value length] == 0 || [value length] > 32) {
        return NO;
    }
    NSCharacterSet *letters = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyz"];
    return [value rangeOfCharacterFromSet:letters.invertedSet].location == NSNotFound;
}

@interface GS26AppIconHandler : NSObject <WKScriptMessageHandlerWithReply>
@property(nonatomic) BOOL changing;
#if !TARGET_OS_IOS
@property(nonatomic, copy) NSString *activeIcon;
#endif
@end

#if !TARGET_OS_IOS
static NSString *const GS26DockIconPreference = @"GS26DockIcon";
static BOOL GS26ShowDockIcon(NSString *icon) {
    NSImage *image = nil;
    if (![icon isEqualToString:GS26PrimaryIcon]) {
        NSURL *url = [NSBundle.mainBundle URLForResource:icon withExtension:@"icns" subdirectory:@"AppIcons"];
        image = url ? [[NSImage alloc] initWithContentsOfURL:url] : nil;
        if (!image.isValid) {
            return NO;
        }
    }
    NSApplication.sharedApplication.applicationIconImage = image;
    return YES;
}
#endif

@implementation GS26AppIconHandler
- (void)userContentController:(WKUserContentController *)controller
      didReceiveScriptMessage:(WKScriptMessage *)message
                 replyHandler:(GS26IconReply)reply {
    // A remote iframe can see WebKit's page-world handler too. Check the actual sender.
    if (!message.frameInfo.isMainFrame || !GS26AppDocument(message.frameInfo.request.URL)
        || !GS26AppDocument(message.webView.URL)) {
        reply(nil, @"Icon changes are available only in the app.");
        return;
    }
    NSDictionary *request = [message.body isKindOfClass:NSDictionary.class] ? message.body : nil;
    NSString *action = request[@"action"];
    BOOL read = [action isEqual:@"current"];
    if (!read && (![action isEqual:@"apply"] || !GS26IconIdentifier(request[@"id"]))) {
        reply(nil, @"Unknown app icon.");
        return;
    }
    NSString *requested = request[@"id"];
#if TARGET_OS_IOS
    UIApplication *app = UIApplication.sharedApplication;
    NSString *catalogName = app.alternateIconName;
    NSString *current = !catalogName ? GS26PrimaryIcon :
        ([catalogName hasPrefix:@"AppIcon-"] ? [catalogName substringFromIndex:@"AppIcon-".length] : nil);
    if (!app.supportsAlternateIcons) {
        reply(nil, @"This device cannot change the Home Screen icon.");
        return;
    }
    if (read) {
        reply(current, current ? nil : @"The current Home Screen icon is unknown.");
        return;
    }
    if (self.changing) {
        reply(nil, @"An icon change is already in progress.");
        return;
    }
    if ([current isEqual:requested]) {
        reply(current, nil);
        return;
    }
    NSString *name = [requested isEqual:GS26PrimaryIcon] ? nil : [@"AppIcon-" stringByAppendingString:requested];
    if (name) {
        NSDictionary *plist = NSBundle.mainBundle.infoDictionary;
        NSDictionary *icons = UIDevice.currentDevice.userInterfaceIdiom == UIUserInterfaceIdiomPad
            ? (plist[@"CFBundleIcons~ipad"] ?: plist[@"CFBundleIcons"]) : plist[@"CFBundleIcons"];
        if (!icons[@"CFBundleAlternateIcons"][name]) {
            reply(nil, @"This icon is missing from the installed app.");
            return;
        }
    }
    self.changing = YES;
    [app setAlternateIconName:name completionHandler:^(NSError *error) {
        // UIKit may complete on a private queue. WebKit and app state belong to the main thread.
        dispatch_async(dispatch_get_main_queue(), ^{
            self.changing = NO;
            reply(error ? nil : requested, error ? @"The Home Screen icon could not be changed." : nil);
        });
    }];
#else
    if (read) {
        reply(self.activeIcon, nil);
        return;
    }
    if (!GS26ShowDockIcon(requested)) {
        reply(nil, @"The Dock icon could not be loaded.");
        return;
    }
    self.activeIcon = requested;
    [NSUserDefaults.standardUserDefaults setObject:requested forKey:GS26DockIconPreference];
    reply(requested, nil);
#endif
}
@end

void GS26InstallAppIconHandler(WKWebView *webView) {
    static char installed;
    WKUserContentController *controller = webView.configuration.userContentController;
    if (!controller || objc_getAssociatedObject(controller, &installed)) {
        return;
    }
    GS26AppIconHandler *handler = [[GS26AppIconHandler alloc] init];
#if !TARGET_OS_IOS
    NSString *saved = [NSUserDefaults.standardUserDefaults stringForKey:GS26DockIconPreference];
    handler.activeIcon = GS26PrimaryIcon;
    if (GS26IconIdentifier(saved) && GS26ShowDockIcon(saved)) {
        handler.activeIcon = saved;
    }
#endif
    [controller addScriptMessageHandlerWithReply:handler contentWorld:WKContentWorld.pageWorld name:GS26IconHandlerName];
    objc_setAssociatedObject(controller, &installed, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

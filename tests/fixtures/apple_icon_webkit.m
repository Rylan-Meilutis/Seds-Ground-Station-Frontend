// Runs inside a disposable macOS .app using WebKit, AppKit and bundled ICNS files.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import "AppIconShim.h"

@interface IconTestPage : NSObject <WKURLSchemeHandler, WKNavigationDelegate>
@property(nonatomic) BOOL loaded;
@end

@implementation IconTestPage
- (void)webView:(WKWebView *)view startURLSchemeTask:(id<WKURLSchemeTask>)task {
    NSData *html = [@"<!doctype html><title>Icon test</title>" dataUsingEncoding:NSUTF8StringEncoding];
    NSURLResponse *response = [[NSURLResponse alloc] initWithURL:task.request.URL MIMEType:@"text/html"
                                          expectedContentLength:html.length textEncodingName:@"utf-8"];
    [task didReceiveResponse:response];
    [task didReceiveData:html];
    [task didFinish];
}
- (void)webView:(WKWebView *)view stopURLSchemeTask:(id<WKURLSchemeTask>)task {}
- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)navigation { self.loaded = YES; }
@end

static BOOL Wait(BOOL (^complete)(void)) {
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:15];
    while (!complete() && limit.timeIntervalSinceNow > 0) {
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
    }
    return complete();
}

static BOOL Check(WKWebView *view, NSString *action, NSString *icon, NSString *expected) {
    __block BOOL finished = NO;
    __block BOOL ok = NO;
    [view callAsyncJavaScript:@"return await window.webkit.messageHandlers.gs26AppIcon.postMessage(request);"
                    arguments:@{@"request":@{@"action":action, @"id":icon}}
                      inFrame:nil inContentWorld:WKContentWorld.pageWorld
            completionHandler:^(id result, NSError *error) {
        ok = expected ? !error && [result isEqual:expected] : error != nil;
        finished = YES;
    }];
    return Wait(^BOOL{ return finished; }) && ok;
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        // The caller assigns this temporary app a unique bundle identifier.
        IconTestPage *page = [IconTestPage new];
        WKWebViewConfiguration *config = [WKWebViewConfiguration new];
        [config setURLSchemeHandler:page forURLScheme:@"dioxus"];
        WKWebView *view = [[WKWebView alloc] initWithFrame:NSMakeRect(0,0,320,200) configuration:config];
        view.navigationDelegate = page;
        GS26InstallAppIconHandler(view);
        [view loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:@"dioxus://index.html/"]]];
        if (!Wait(^BOOL{ return page.loaded; })) return 1;
        // Each phase launches a new process with the same disposable defaults domain.
        NSString *phase = argc == 2 ? [NSString stringWithUTF8String:argv[1]] : nil;
        if ([phase isEqual:@"set"]) {
            BOOL success = Check(view,@"current",@"",@"station") && Check(view,@"apply",@"dish",@"dish");
            return success ? 0 : 2;
        }
        if ([phase isEqual:@"restored"]) {
            NSURL *url = [NSBundle.mainBundle URLForResource:@"dish" withExtension:@"icns" subdirectory:@"AppIcons"];
            NSImage *expected = [[NSImage alloc] initWithContentsOfURL:url];
            BOOL success = Check(view,@"current",@"",@"dish") &&
                [NSApplication.sharedApplication.applicationIconImage.TIFFRepresentation
                     isEqualToData:expected.TIFFRepresentation] &&
                Check(view,@"apply",@"absent",nil) && Check(view,@"current",@"",@"dish") &&
                Check(view,@"apply",@"station",@"station");
            return success ? 0 : 3;
        }
        BOOL success = Check(view,@"current",@"",@"station") && Check(view,@"apply",@"dish",@"dish")
            && NSApplication.sharedApplication.applicationIconImage.isValid
            && Check(view,@"current",@"",@"dish") && Check(view,@"apply",@"absent",nil)
            && Check(view,@"current",@"",@"dish") && Check(view,@"apply",@"station",@"station");
        [NSUserDefaults.standardUserDefaults removePersistentDomainForName:NSBundle.mainBundle.bundleIdentifier];
        return success ? 0 : 2;
    }
}

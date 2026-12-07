// LocationShim.m
//
// iOS/macOS Objective-C shim for:
//  - Requesting Location permission + streaming coordinates to a Rust callback
//  - Triggering the Local Network permission prompt by doing a short-lived TCP
//  connect
//    using Network.framework to the user-provided host/port
//  - Preventing sleep on iOS via UIApplication.idleTimerDisabled (no-op on
//  macOS)
//
// Build:
//  - Compile with ARC: -fobjc-arc
//  - Link frameworks: CoreLocation.framework, Network.framework
//  - iOS only: UIKit.framework
//

#include "GS26GeoPosition.h"
#import <CoreLocation/CoreLocation.h>
#import <Foundation/Foundation.h>
#import <Network/Network.h>
#import <TargetConditionals.h>
#import <dispatch/dispatch.h>

#if TARGET_OS_IOS
#import <UIKit/UIKit.h>
#endif

#pragma mark - Location shim

typedef void (*LocationCallback)(double lat, double lon, double altitude_m);
typedef void (*HeadingCallback)(double heading_deg);

static volatile int g_gs26_auth_status = -999;
static volatile int g_gs26_location_started = 0;
static volatile int g_gs26_heading_started = 0;
static volatile int g_gs26_location_callback_seen = 0;
static volatile int g_gs26_heading_callback_seen = 0;
static volatile int g_gs26_last_location_error_code = -1; // -1: none yet
static volatile double g_gs26_last_horizontal_accuracy = NAN;
static volatile double g_gs26_last_location_unix_s = NAN;

@interface GS26LocationShim : NSObject <CLLocationManagerDelegate>
@property(nonatomic, strong) CLLocationManager *mgr;
@property(nonatomic, assign) LocationCallback cb;
@property(nonatomic, assign) HeadingCallback headingCb;
- (void)kickLocationAuthFlow;
- (void)requestAuthorizationIfNeeded;
- (void)startSensorsIfAuthorized;
- (void)resumeSensorsOnForeground;
- (void)deliverCachedLocation;
@end

@implementation GS26LocationShim

- (void)startSensorsIfAuthorized {
  // iOS 14 / macOS 11 API; both are below the deployment targets.
  CLAuthorizationStatus status = self.mgr.authorizationStatus;
  g_gs26_auth_status = (int)status;

  BOOL authorized = NO;
#if TARGET_OS_OSX
  authorized = (status == kCLAuthorizationStatusAuthorized);
#else
  authorized = (status == kCLAuthorizationStatusAuthorizedAlways) ||
               (status == kCLAuthorizationStatusAuthorizedWhenInUse);
#endif

  if (authorized) {
    if (!g_gs26_location_started) {
      [self.mgr startUpdatingLocation];
      g_gs26_location_started = 1;
    }
    if (!g_gs26_heading_started && [CLLocationManager headingAvailable]) {
      [self.mgr startUpdatingHeading];
      g_gs26_heading_started = 1;
    }
  }
}

// Back in the foreground: start the updates again even if they were started
// before. A process launched in the background (the watch asking the phone
// for data) starts its manager while a "When In Use" app may not get
// locations, and iOS can stop the updates of a suspended app; the "started"
// flags alone would then keep the map without a fix ("Native GPS has not
// provided coordinates yet") until the app is killed. startUpdatingLocation
// on a running manager is harmless. The manager's cached location is handed
// over at once so the map and the proximity lock have a fix before the next
// update arrives (a stationary device may not send one for a while).
- (void)resumeSensorsOnForeground {
  g_gs26_location_started = 0;
  g_gs26_heading_started = 0;
  [self requestAuthorizationIfNeeded];
  [self startSensorsIfAuthorized];
  [self deliverCachedLocation];
}

- (void)deliverCachedLocation {
  CLLocation *cached = self.mgr.location;
  if (!cached || !self.cb || cached.horizontalAccuracy < 0)
    return;
  double at = cached.timestamp.timeIntervalSince1970;
  if (!isnan(g_gs26_last_location_unix_s) && at <= g_gs26_last_location_unix_s)
    return;
  [self locationManager:self.mgr didUpdateLocations:@[ cached ]];
}

- (void)requestAuthorizationIfNeeded {
  // iOS 14 / macOS 11 API; both are below the deployment targets.
  CLAuthorizationStatus status = self.mgr.authorizationStatus;
  g_gs26_auth_status = (int)status;

  if (status == kCLAuthorizationStatusNotDetermined &&
      [self.mgr respondsToSelector:@selector(requestWhenInUseAuthorization)]) {
    [self.mgr requestWhenInUseAuthorization];
  }
}

- (void)kickLocationAuthFlow {
  [self requestAuthorizationIfNeeded];
  [self startSensorsIfAuthorized];

#if TARGET_OS_IOS
  dispatch_after(
      dispatch_time(DISPATCH_TIME_NOW, (int64_t)(300 * NSEC_PER_MSEC)),
      dispatch_get_main_queue(), ^{
        [self requestAuthorizationIfNeeded];
        [self startSensorsIfAuthorized];
      });

  dispatch_after(
      dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1200 * NSEC_PER_MSEC)),
      dispatch_get_main_queue(), ^{
        [self requestAuthorizationIfNeeded];
        [self startSensorsIfAuthorized];
      });
#endif
}

- (instancetype)initWithCallback:(LocationCallback)cb {
  self = [super init];
  if (!self)
    return nil;

  _cb = cb;

  _mgr = [[CLLocationManager alloc] init];
  _mgr.delegate = self;
  _mgr.desiredAccuracy = kCLLocationAccuracyBest;
  _mgr.distanceFilter = kCLDistanceFilterNone;
#if TARGET_OS_IOS
  _mgr.pausesLocationUpdatesAutomatically = NO;
  _mgr.activityType = CLActivityTypeOtherNavigation;
#endif
  _mgr.headingFilter = kCLHeadingFilterNone;
  // iOS can ignore an early auth request if it happens before the app is fully
  // active.
  dispatch_async(dispatch_get_main_queue(), ^{
    [self kickLocationAuthFlow];
  });

#if TARGET_OS_IOS
  [[NSNotificationCenter defaultCenter]
      addObserverForName:UIApplicationDidBecomeActiveNotification
                  object:nil
                   queue:[NSOperationQueue mainQueue]
              usingBlock:^(__unused NSNotification *note) {
                [self resumeSensorsOnForeground];
                [self kickLocationAuthFlow];
              }];
#endif
  return self;
}

- (void)locationManagerDidChangeAuthorization:(CLLocationManager *)manager {
  (void)manager;
  [self startSensorsIfAuthorized];
}

- (void)locationManager:(CLLocationManager *)manager
    didChangeAuthorizationStatus:(CLAuthorizationStatus)status {
  (void)manager;
  g_gs26_auth_status = (int)status;
  [self startSensorsIfAuthorized];
}

- (void)locationManager:(CLLocationManager *)manager
     didUpdateLocations:(NSArray<CLLocation *> *)locations {
  (void)manager;
  CLLocation *last = locations.lastObject;
  if (!last || !self.cb)
    return;
  // No fix (an invalid or zeroed coordinate) is no position.
  if (!gs26_valid_lat_lon(last.coordinate.latitude, last.coordinate.longitude))
    return;
  g_gs26_location_callback_seen = 1;
  g_gs26_last_horizontal_accuracy =
      last.horizontalAccuracy >= 0 ? last.horizontalAccuracy : NAN;
  g_gs26_last_location_unix_s = last.timestamp.timeIntervalSince1970;
  double altitude = last.verticalAccuracy >= 0 ? last.altitude : NAN;
  self.cb(last.coordinate.latitude, last.coordinate.longitude, altitude);
}

- (void)locationManager:(CLLocationManager *)manager
       didFailWithError:(NSError *)error {
  (void)manager;
  g_gs26_last_location_error_code = (int)error.code;
  // Denied stops the updates for good: start again once the app is active
  // and authorised (resumeSensorsOnForeground).
  if (error.code == kCLErrorDenied)
    g_gs26_location_started = 0;
}

- (void)locationManager:(CLLocationManager *)manager
       didUpdateHeading:(CLHeading *)newHeading {
  (void)manager;
  if (!self.headingCb || !newHeading)
    return;

  CLLocationDirection heading = newHeading.trueHeading;
  if (heading < 0) {
    heading = newHeading.magneticHeading;
  }
  if (heading < 0)
    return;

  g_gs26_heading_callback_seen = 1;
  self.headingCb((double)heading);
}

@end

static GS26LocationShim *g_shim = nil;

// Export a plain C symbol Rust can link against.
void gs26_location_start(LocationCallback cb) {
  dispatch_async(dispatch_get_main_queue(), ^{
    @autoreleasepool {
      if (!g_shim) {
        g_shim = [[GS26LocationShim alloc] initWithCallback:cb];
      } else {
        g_shim.cb = cb;
        [g_shim kickLocationAuthFlow];
      }
    }
  });
}

void gs26_heading_start(HeadingCallback cb) {
  dispatch_async(dispatch_get_main_queue(), ^{
    @autoreleasepool {
      if (!g_shim) {
        g_shim = [[GS26LocationShim alloc] initWithCallback:NULL];
      }
      g_shim.headingCb = cb;
      [g_shim startSensorsIfAuthorized];
    }
  });
}

int gs26_location_auth_status(void) { return g_gs26_auth_status; }
int gs26_location_started(void) { return g_gs26_location_started; }
int gs26_heading_started(void) { return g_gs26_heading_started; }
int gs26_location_callback_seen(void) { return g_gs26_location_callback_seen; }
int gs26_heading_callback_seen(void) { return g_gs26_heading_callback_seen; }
int gs26_last_location_error_code(void) {
  return g_gs26_last_location_error_code;
}
// Horizontal accuracy (metres) and fix time of the most recent location;
// NAN until a location has been delivered.
double gs26_last_horizontal_accuracy(void) {
  return g_gs26_last_horizontal_accuracy;
}
double gs26_last_location_unix_s(void) { return g_gs26_last_location_unix_s; }
// Precise or approximate location (iOS 14+): 0 full, 1 reduced, -1 unknown
// (no manager yet, or macOS). For the app's log.
int gs26_location_accuracy_authorization(void) {
#if TARGET_OS_IOS
  if (!g_shim || !g_shim.mgr)
    return -1;
  return (int)g_shim.mgr.accuracyAuthorization;
#else
  return -1;
#endif
}

#pragma mark - Keep awake (iOS only)

// iOS: prevent sleep while app is open.
// macOS: no-op.
void gs26_set_idle_timer_disabled(int disabled) {
#if TARGET_OS_IOS
  dispatch_async(dispatch_get_main_queue(), ^{
    [UIApplication sharedApplication].idleTimerDisabled = (disabled != 0);
  });
#else
  (void)disabled;
#endif
}

#pragma mark - Local Network prompt shim (Network.framework)

static dispatch_queue_t gs26_net_queue(void) {
  static dispatch_queue_t q;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    q = dispatch_queue_create("com.ubsed.gs26.localnet", DISPATCH_QUEUE_SERIAL);
  });
  return q;
}

// Keep short-lived connections alive until their callbacks fire.
static NSMutableSet<id> *gs26_live_conns(void) {
  static NSMutableSet<id> *s;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    s = [[NSMutableSet alloc] init];
  });
  return s;
}

static NSString *gs26_string_from_c(const char *s) {
  if (!s)
    return nil;
  return [NSString stringWithUTF8String:s];
}

// Make a short-lived TCP connection attempt.
// - Resolves hostname (Network.framework)
// - Attempts connect
// - Cancels on ready/failed/cancelled or after timeout
static void gs26_poke_host_port(NSString *host, uint16_t port,
                                uint32_t timeout_ms) {
  if (host.length == 0)
    return;
  if (port == 0)
    port = 80;
  if (timeout_ms == 0)
    timeout_ms = 900;

  dispatch_queue_t q = gs26_net_queue();

  NSString *portStr = [NSString stringWithFormat:@"%u", (unsigned)port];
  nw_endpoint_t ep =
      nw_endpoint_create_host(host.UTF8String, portStr.UTF8String);

  // Plain TCP (TLS disabled).
  // Modern Network.framework supports:
  //   nw_parameters_create_secure_tcp(NW_PARAMETERS_DISABLE_PROTOCOL,
  //                                  NW_PARAMETERS_DEFAULT_CONFIGURATION);
  nw_parameters_t params = nw_parameters_create_secure_tcp(
      NW_PARAMETERS_DISABLE_PROTOCOL, NW_PARAMETERS_DEFAULT_CONFIGURATION);

  nw_connection_t conn = nw_connection_create(ep, params);
  nw_connection_set_queue(conn, q);

  @synchronized(gs26_live_conns()) {
    [gs26_live_conns() addObject:conn];
  }

  __block BOOL finished = NO;

  void (^finish)(void) = ^{
    if (finished)
      return;
    finished = YES;

    nw_connection_cancel(conn);

    @synchronized(gs26_live_conns()) {
      [gs26_live_conns() removeObject:conn];
    }
  };

  nw_connection_set_state_changed_handler(
      conn, ^(nw_connection_state_t state, nw_error_t error) {
        (void)error;

        if (state == nw_connection_state_ready) {
          finish();
          return;
        }

        if (state == nw_connection_state_failed ||
            state == nw_connection_state_cancelled) {
          finish();
          return;
        }
      });

  nw_connection_start(conn);

  dispatch_after(dispatch_time(DISPATCH_TIME_NOW,
                               (int64_t)timeout_ms * (int64_t)NSEC_PER_MSEC),
                 q, ^{
                   finish();
                 });
}

// Public C API: poke a host + port
void gs26_localnet_poke_host_port(const char *host, uint16_t port) {
  @autoreleasepool {
    NSString *h = gs26_string_from_c(host);
    gs26_poke_host_port(h, port, 900);
  }
}

// Public C API: poke from a URL like "http://192.168.1.50:3000" or
// "https://example.com:3000"
void gs26_localnet_poke_url(const char *url_cstr) {
  @autoreleasepool {
    NSString *urlStr = gs26_string_from_c(url_cstr);
    if (urlStr.length == 0)
      return;

    NSURLComponents *c = [NSURLComponents componentsWithString:urlStr];
    NSString *host = c.host;
    NSNumber *portNum = c.port;

    // If user typed without scheme, try adding http://
    if (host.length == 0) {
      NSURLComponents *c2 = [NSURLComponents
          componentsWithString:[@"http://" stringByAppendingString:urlStr]];
      host = c2.host;
      portNum = c2.port;
      c = c2;
    }

    if (host.length == 0)
      return;

    uint16_t port = 80;
    if (portNum != nil) {
      NSInteger p = portNum.integerValue;
      if (p > 0 && p <= 65535)
        port = (uint16_t)p;
    } else {
      NSString *scheme = c.scheme.lowercaseString;
      if ([scheme isEqualToString:@"https"])
        port = 443;
    }

    gs26_poke_host_port(host, port, 900);
  }
}

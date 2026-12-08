// Proximity lock, iOS side (docs/proximity-lock.md; Rust:
// src/telemetry_dashboard/safety/proximity_native.rs).
//
// Its own CLLocationManager, separate from the map's LocationShim:
//  * asks for "When In Use" and then "Always" authorization when the user
//    agrees in the app's explanation;
//  * while the user takes part: standard location updates that continue in
//    the background (UIBackgroundModes "location",
//    allowsBackgroundLocationUpdates, pausesLocationUpdatesAutomatically NO,
//    the blue indicator shown). That keeps the app, and the Rust reporter,
//    running in the background for as long as iOS allows, without relaunch
//    triggers. Location runs even with no pad (start with a NaN centre) so a
//    fix is ready the moment the pad is set;
//  * battery: far from the pad (beyond 1 km past the fence) it asks for
//    ~100 m accuracy and a 50 m distance filter; near it, ~10 m and 5 m. The
//    decision near the fence edge is what needs precision;
//  * a held fix never ages out because the phone stays put: the distance
//    filter delivers only movement, so while location runs a timer lifts the
//    filter every kFixRefreshS (60 s, FOREGROUND_FIX_REFRESH_MS in Rust) until
//    the next update arrives, which refreshes the fix's timestamp. GPS is
//    already on for the standard updates, so this costs one extra callback a
//    minute, not a radio wake. The timer runs only while location does (stop
//    ends both), so a device that is not taking part does no location work.
//    "Stale" then means refreshes stopped (no fix, services off, permission
//    lost), never "the position did not change";
//  * keeps the latest fix for Rust, which decides in range / out of range
//    and sends only that flag. Nothing here sends a location anywhere.
//
// Closing the app (swiping it away in the app switcher) ends it: standard
// updates never relaunch a terminated app, and this shim uses nothing that
// does (no significant-change, region/geofence, visit or condition
// monitoring; tests/test_background_launch_policy.py checks). Builds before
// 2026-12 registered significant-change and region monitoring, which iOS
// keeps across launches and which relaunched the app in the background
// whenever the phone moved; every launch now cancels those registrations
// (+load below), so an updated app stops being relaunched after its first
// run.
//
// Location starts only in a process the user opened (the app became active
// at least once). A background launch for something else (the Apple Watch
// asking for a snapshot or a settings sync, docs/watch-companion.md) never
// starts it: a start requested before the user opens the app waits for that.

#include "GS26GeoPosition.h"
#import <CoreLocation/CoreLocation.h>
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#include <stdatomic.h>

static atomic_int g_auth = 0;
// The app has been active (opened by the user) in this process.
static atomic_int g_opened = 0;
// For the app's log (location_diag.rs): 0 off, 1 running, 2 waiting for the
// user to open the app (background launch), 3 asked to start but not
// authorised; and the last CLLocationManager error code (-1: none).
static atomic_int g_state = 0;
static atomic_int g_last_error = -1;
static double g_lat = NAN, g_lon = NAN, g_acc = NAN, g_unix_s = NAN;
static NSObject *g_fix_lock;
// How often a held fix is refreshed without movement (Rust
// proximity_lock::FOREGROUND_FIX_REFRESH_MS; well inside OWN_FIX_FRESH_MS).
static const NSTimeInterval kFixRefreshS = 60.0;

@interface GS26ProximityShim : NSObject <CLLocationManagerDelegate>
@property(nonatomic, strong) CLLocationManager *mgr;
@property(nonatomic, assign) BOOL running;
@property(nonatomic, assign) BOOL wantAlways;
@property(nonatomic, assign) CLLocationCoordinate2D centre;
@property(nonatomic, assign) double fenceRadius;
@property(nonatomic, assign) BOOL hasCentre;
// The periodic fresh-fix request while location runs (see the header).
@property(nonatomic, strong) NSTimer *refreshTimer;
// The distance filter is lifted until the next update (a refresh is due).
@property(nonatomic, assign) BOOL refreshing;
// A start requested before the user opened the app: applied on open.
@property(nonatomic, assign) BOOL pendingStart;
@property(nonatomic, assign) double pendingLat;
@property(nonatomic, assign) double pendingLon;
@property(nonatomic, assign) double pendingRadius;
@end

@implementation GS26ProximityShim

+ (instancetype)shared {
  static GS26ProximityShim *s;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    s = [GS26ProximityShim new];
    g_fix_lock = [NSObject new];
  });
  return s;
}

- (CLLocationManager *)manager {
  if (!self.mgr) {
    self.mgr = [CLLocationManager new];
    self.mgr.delegate = self;
    self.mgr.desiredAccuracy = kCLLocationAccuracyNearestTenMeters;
    self.mgr.distanceFilter = 5.0;
    self.mgr.pausesLocationUpdatesAutomatically = NO;
    self.mgr.activityType = CLActivityTypeOther;
    [self refreshAuth];
  }
  return self.mgr;
}

- (void)refreshAuth {
  CLAuthorizationStatus status = self.mgr.authorizationStatus;
  int code = (int)status;
  if (![CLLocationManager locationServicesEnabled]) {
    code = 5;
  }
  atomic_store(&g_auth, code);
}

- (BOOL)authorized {
  int a = atomic_load(&g_auth);
  return a == kCLAuthorizationStatusAuthorizedAlways || a == kCLAuthorizationStatusAuthorizedWhenInUse;
}

- (void)request:(BOOL)always {
  CLLocationManager *m = [self manager];
  self.wantAlways = always;
  int a = atomic_load(&g_auth);
  if (a == kCLAuthorizationStatusNotDetermined) {
    // From iOS 13 this grants "While Using" and asks about "Always" later.
    if (always) {
      [m requestAlwaysAuthorization];
    } else {
      [m requestWhenInUseAuthorization];
    }
  } else if (a == kCLAuthorizationStatusAuthorizedWhenInUse && always) {
    // iOS shows the upgrade prompt once; after that only Settings can.
    [m requestAlwaysAuthorization];
  }
}

- (void)startAtLat:(double)lat lon:(double)lon radius:(double)radius {
  if (!atomic_load(&g_opened)) {
    // Launched in the background (the watch): wait for the user to open it.
    self.pendingStart = YES;
    self.pendingLat = lat;
    self.pendingLon = lon;
    self.pendingRadius = radius;
    atomic_store(&g_state, 2);
    return;
  }
  self.pendingStart = NO;
  CLLocationManager *m = [self manager];
  [self refreshAuth];
  if (![self authorized]) {
    atomic_store(&g_state, 3);
    return;
  }
  atomic_store(&g_state, 1);
  m.allowsBackgroundLocationUpdates = YES;
  m.pausesLocationUpdatesAutomatically = NO;
  m.showsBackgroundLocationIndicator = YES;
  if (!self.running) {
    [m startUpdatingLocation];
    self.running = YES;
  }
  [self startFixRefresh];
  BOOL hasCentre = !isnan(lat) && !isnan(lon) && CLLocationCoordinate2DIsValid(CLLocationCoordinate2DMake(lat, lon));
  self.hasCentre = hasCentre;
  if (hasCentre) {
    self.centre = CLLocationCoordinate2DMake(lat, lon);
    self.fenceRadius = radius;
  }
  [self adaptAccuracy:hasCentre ? m.location : nil];
}

// Coarse and sparse while far from the pad, fine near it (see the header).
- (void)adaptAccuracy:(CLLocation *)loc {
  BOOL far = YES;
  if (self.hasCentre && loc && loc.horizontalAccuracy >= 0) {
    CLLocation *centre = [[CLLocation alloc] initWithLatitude:self.centre.latitude
                                                   longitude:self.centre.longitude];
    far = [loc distanceFromLocation:centre] - loc.horizontalAccuracy > self.fenceRadius + 1000.0;
  } else if (self.hasCentre) {
    far = NO;  // no fix yet: be precise until one says otherwise
  }
  CLLocationAccuracy accuracy = far ? kCLLocationAccuracyHundredMeters : kCLLocationAccuracyNearestTenMeters;
  // While a refresh is due every update passes, so the next one arrives.
  CLLocationDistance filter = self.refreshing ? kCLDistanceFilterNone : (far ? 50.0 : 5.0);
  if (self.mgr.desiredAccuracy != accuracy) {
    self.mgr.desiredAccuracy = accuracy;
  }
  if (self.mgr.distanceFilter != filter) {
    self.mgr.distanceFilter = filter;
  }
}

// A fresh fix every kFixRefreshS while location runs, moving or not.
- (void)startFixRefresh {
  if (self.refreshTimer) {
    return;
  }
  __weak GS26ProximityShim *weakSelf = self;
  self.refreshTimer = [NSTimer scheduledTimerWithTimeInterval:kFixRefreshS
                                                      repeats:YES
                                                        block:^(NSTimer *timer) {
                                                          [weakSelf requestFreshFix];
                                                        }];
  // Let iOS group the wake with others (power).
  self.refreshTimer.tolerance = 10.0;
}

- (void)stopFixRefresh {
  [self.refreshTimer invalidate];
  self.refreshTimer = nil;
  self.refreshing = NO;
}

// Lift the distance filter until the next update (didUpdateLocations puts it
// back): a stationary phone then delivers its current fix with a new
// timestamp. requestLocation is not used: it is meant for apps without
// standard updates running.
- (void)requestFreshFix {
  if (!self.running || !self.mgr) {
    [self stopFixRefresh];
    return;
  }
  self.refreshing = YES;
  self.mgr.distanceFilter = kCLDistanceFilterNone;
}

- (void)stop {
  self.pendingStart = NO;
  atomic_store(&g_state, 0);
  [self stopFixRefresh];
  if (!self.mgr) {
    return;
  }
  [self.mgr stopUpdatingLocation];
  self.mgr.allowsBackgroundLocationUpdates = NO;
  self.running = NO;
}

// Relaunch triggers persist across launches (iOS keeps them for the app, not
// for a process). Cancel any an older build registered, before anything else
// runs: only stop calls, so nothing can relaunch this app after it is
// closed. Stopping is per app, so a fresh manager cancels them.
- (void)cancelRelaunchTriggers {
  CLLocationManager *m = [self manager];
  [m stopMonitoringSignificantLocationChanges];
  [m stopMonitoringVisits];
  for (CLRegion *region in [m.monitoredRegions copy]) {
    [m stopMonitoringForRegion:region];
  }
}

+ (void)load {
  // Runs for every launch (foreground or a relaunch by an old trigger)
  // once UIKit has finished launching, on the main queue.
  [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationDidFinishLaunchingNotification
                                                    object:nil
                                                     queue:[NSOperationQueue mainQueue]
                                                usingBlock:^(NSNotification *note) {
                                                  [[GS26ProximityShim shared] cancelRelaunchTriggers];
                                                }];
  [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationDidBecomeActiveNotification
                                                    object:nil
                                                     queue:[NSOperationQueue mainQueue]
                                                usingBlock:^(NSNotification *note) {
                                                  atomic_store(&g_opened, 1);
                                                  GS26ProximityShim *s = [GS26ProximityShim shared];
                                                  if (s.pendingStart) {
                                                    [s startAtLat:s.pendingLat
                                                              lon:s.pendingLon
                                                           radius:s.pendingRadius];
                                                  }
                                                }];
}

- (void)locationManagerDidChangeAuthorization:(CLLocationManager *)manager {
  [self refreshAuth];
}

- (void)locationManager:(CLLocationManager *)manager didChangeAuthorizationStatus:(CLAuthorizationStatus)status {
  [self refreshAuth];
}

- (void)locationManager:(CLLocationManager *)manager didUpdateLocations:(NSArray<CLLocation *> *)locations {
  CLLocation *loc = locations.lastObject;
  if (!loc || loc.horizontalAccuracy < 0 ||
      !gs26_valid_lat_lon(loc.coordinate.latitude, loc.coordinate.longitude)) {
    return;
  }
  @synchronized(g_fix_lock) {
    g_lat = loc.coordinate.latitude;
    g_lon = loc.coordinate.longitude;
    g_acc = loc.horizontalAccuracy;
    g_unix_s = loc.timestamp.timeIntervalSince1970;
  }
  // The refresh got its fix: back to the movement filter.
  self.refreshing = NO;
  [self adaptAccuracy:loc];
}

- (void)locationManager:(CLLocationManager *)manager didFailWithError:(NSError *)error {
  // kCLErrorLocationUnknown is transient; denial arrives as an authorization change.
  // Kept for the app's log only.
  atomic_store(&g_last_error, (int)error.code);
}

@end

int gs26_proximity_auth_status(void) {
  GS26ProximityShim *s = [GS26ProximityShim shared];
  if (!s.mgr) {
    // Read the status without creating the manager off the main thread.
    dispatch_async(dispatch_get_main_queue(), ^{
      [s manager];
    });
  }
  return atomic_load(&g_auth);
}

int gs26_proximity_state(void) { return atomic_load(&g_state); }
int gs26_proximity_last_error_code(void) { return atomic_load(&g_last_error); }

void gs26_proximity_request(int always) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [[GS26ProximityShim shared] request:always != 0];
  });
}

void gs26_proximity_start(double lat, double lon, double radius_m) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [[GS26ProximityShim shared] startAtLat:lat lon:lon radius:radius_m];
  });
}

void gs26_proximity_stop(void) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [[GS26ProximityShim shared] stop];
  });
}

int gs26_proximity_last_fix(double *lat, double *lon, double *accuracy_m, double *unix_s) {
  [GS26ProximityShim shared];
  int ok = 0;
  @synchronized(g_fix_lock) {
    if (!isnan(g_lat) && !isnan(g_lon) && !isnan(g_unix_s)) {
      *lat = g_lat;
      *lon = g_lon;
      *accuracy_m = g_acc;
      *unix_s = g_unix_s;
      ok = 1;
    }
  }
  return ok;
}

void gs26_proximity_open_settings(void) {
  dispatch_async(dispatch_get_main_queue(), ^{
    NSURL *url = [NSURL URLWithString:UIApplicationOpenSettingsURLString];
    if (url) {
      [[UIApplication sharedApplication] openURL:url options:@{} completionHandler:nil];
    }
  });
}

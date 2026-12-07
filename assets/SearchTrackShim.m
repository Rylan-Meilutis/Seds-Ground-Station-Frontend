// Recovery search track in the background, iOS side (docs/proximity-lock.md
// "Recovery search in the background"; Rust:
// src/telemetry_dashboard/recovery/recovery_search_native.rs).
//
// Rust starts this only while the user shares their track: the station's
// search is running, the user opted in on this device for that search, and
// location is allowed. It stops it when the user stops sharing, the search
// ends, or the dashboard goes away.
//
// Its own CLLocationManager, separate from the map's LocationShim and the
// proximity lock's ProximityShim:
//  * standard location updates that continue in the background
//    (UIBackgroundModes "location", allowsBackgroundLocationUpdates) with the
//    blue location indicator always shown (showsBackgroundLocationIndicator),
//    so the user can see that the track is being recorded;
//  * "While Using" is enough: updates started from the open app continue in
//    the background. It never asks for "Always";
//  * every fix waits in a bounded buffer here until Rust takes it into the
//    search outbox (the same thinning and upload as foreground fixes).
//    Nothing here sends a location anywhere.
//
// If iOS terminates the app (or the user closes it), recording stops and
// nothing relaunches it for this; fixes Rust already took are in the
// persisted outbox and are uploaded when the user opens the app again.
// Recording starts only in a process the user opened: a background launch
// by the Apple Watch (a sync) never starts it; a start requested then waits
// for the user to open the app (tests/test_background_launch_policy.py).

#include "GS26GeoPosition.h"
#import <CoreLocation/CoreLocation.h>
#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#include <stdatomic.h>

// The app has been active (opened by the user) in this process.
static atomic_int g_search_opened = 0;

// About 28 hours at one fix every 5 s; the oldest are dropped first.
#define GS26_SEARCH_MAX_FIXES 20000

typedef struct {
  double lat, lon, acc, unix_s;
} GS26SearchFix;

static GS26SearchFix g_fixes[GS26_SEARCH_MAX_FIXES];
static int g_head = 0;   // index of the oldest fix
static int g_count = 0;
static NSObject *g_search_lock;

@interface GS26SearchTrackShim : NSObject <CLLocationManagerDelegate>
@property(nonatomic, strong) CLLocationManager *mgr;
@property(nonatomic, assign) BOOL running;
// A start requested before the user opened the app: applied on open.
@property(nonatomic, assign) BOOL pendingStart;
@end

@implementation GS26SearchTrackShim

+ (void)load {
  [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationDidBecomeActiveNotification
                                                    object:nil
                                                     queue:[NSOperationQueue mainQueue]
                                                usingBlock:^(NSNotification *note) {
                                                  atomic_store(&g_search_opened, 1);
                                                  GS26SearchTrackShim *s = [GS26SearchTrackShim shared];
                                                  if (s.pendingStart) {
                                                    [s start];
                                                  }
                                                }];
}

+ (instancetype)shared {
  static GS26SearchTrackShim *s;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    s = [GS26SearchTrackShim new];
    g_search_lock = [NSObject new];
  });
  return s;
}

- (CLLocationManager *)manager {
  if (!self.mgr) {
    self.mgr = [CLLocationManager new];
    self.mgr.delegate = self;
    self.mgr.desiredAccuracy = kCLLocationAccuracyBest;
    // The Rust recorder keeps a fix after 5 m or 30 s.
    self.mgr.distanceFilter = 5.0;
    self.mgr.pausesLocationUpdatesAutomatically = NO;
    self.mgr.activityType = CLActivityTypeFitness;
  }
  return self.mgr;
}

- (BOOL)authorized {
  CLAuthorizationStatus status = [self manager].authorizationStatus;
  return [CLLocationManager locationServicesEnabled] &&
         (status == kCLAuthorizationStatusAuthorizedAlways ||
          status == kCLAuthorizationStatusAuthorizedWhenInUse);
}

- (void)start {
  if (!atomic_load(&g_search_opened)) {
    self.pendingStart = YES;
    return;
  }
  self.pendingStart = NO;
  CLLocationManager *m = [self manager];
  if (self.running || ![self authorized]) {
    return;
  }
  m.allowsBackgroundLocationUpdates = YES;
  // The blue indicator: visible whenever this records in the background.
  m.showsBackgroundLocationIndicator = YES;
  [m startUpdatingLocation];
  self.running = YES;
}

- (void)stop {
  self.pendingStart = NO;
  if (self.mgr) {
    [self.mgr stopUpdatingLocation];
    self.mgr.allowsBackgroundLocationUpdates = NO;
  }
  self.running = NO;
  @synchronized(g_search_lock) {
    g_head = 0;
    g_count = 0;
  }
}

- (void)locationManager:(CLLocationManager *)manager didUpdateLocations:(NSArray<CLLocation *> *)locations {
  if (!self.running) {
    return;
  }
  @synchronized(g_search_lock) {
    for (CLLocation *loc in locations) {
      if (loc.horizontalAccuracy < 0 || !CLLocationCoordinate2DIsValid(loc.coordinate) ||
          !gs26_valid_lat_lon(loc.coordinate.latitude, loc.coordinate.longitude)) {
        continue;
      }
      int slot;
      if (g_count < GS26_SEARCH_MAX_FIXES) {
        slot = (g_head + g_count) % GS26_SEARCH_MAX_FIXES;
        g_count++;
      } else {
        slot = g_head;
        g_head = (g_head + 1) % GS26_SEARCH_MAX_FIXES;
      }
      g_fixes[slot] = (GS26SearchFix){
          loc.coordinate.latitude, loc.coordinate.longitude, loc.horizontalAccuracy,
          loc.timestamp.timeIntervalSince1970};
    }
  }
}

- (void)locationManagerDidChangeAuthorization:(CLLocationManager *)manager {
  // Location turned off or denied while recording: stop; Rust sees the
  // permission and starts again once it is allowed.
  if (self.running && ![self authorized]) {
    [self stop];
  }
}

- (void)locationManager:(CLLocationManager *)manager didFailWithError:(NSError *)error {
  // kCLErrorLocationUnknown is transient; denial arrives as an authorization change.
}

@end

void gs26_search_bg_start(void) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [[GS26SearchTrackShim shared] start];
  });
}

void gs26_search_bg_stop(void) {
  dispatch_async(dispatch_get_main_queue(), ^{
    [[GS26SearchTrackShim shared] stop];
  });
}

// Copies up to max_fixes of the oldest buffered fixes into out (lat, lon,
// accuracy m, Unix seconds per fix) and removes them. Returns the count.
int gs26_search_bg_take(double *out, int max_fixes) {
  [GS26SearchTrackShim shared];
  int n = 0;
  if (!out || max_fixes <= 0) {
    return 0;
  }
  @synchronized(g_search_lock) {
    while (n < max_fixes && g_count > 0) {
      GS26SearchFix f = g_fixes[g_head];
      out[n * 4 + 0] = f.lat;
      out[n * 4 + 1] = f.lon;
      out[n * 4 + 2] = f.acc;
      out[n * 4 + 3] = f.unix_s;
      g_head = (g_head + 1) % GS26_SEARCH_MAX_FIXES;
      g_count--;
      n++;
    }
  }
  return n;
}

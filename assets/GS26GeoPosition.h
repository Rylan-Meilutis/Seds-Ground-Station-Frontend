// The app's one position rule on Apple (src/geo_position.rs in Rust): a
// latitude/longitude is a fix only when it is finite, within ±90°/±180° and
// not (0, 0), which is what a receiver without a fix reports. Locations that
// fail it never reach Rust, so the map never draws them.
#ifndef GS26_GEO_POSITION_H
#define GS26_GEO_POSITION_H

#include <math.h>
#include <stdbool.h>

static inline bool gs26_valid_lat_lon(double lat, double lon) {
  return isfinite(lat) && isfinite(lon) && fabs(lat) <= 90.0 && fabs(lon) <= 180.0 &&
         !(fabs(lat) < 0.000001 && fabs(lon) < 0.000001);
}

#endif

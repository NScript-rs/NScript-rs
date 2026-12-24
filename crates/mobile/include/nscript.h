// SPDX-License-Identifier: GPL-2.0-or-later

// The engine for the iPhone app. src/api.rs lists the requests.

#ifndef NSCRIPT_H
#define NSCRIPT_H

#include <stdint.h>

// Takes a request as JSON and gives an answer as JSON, which nscript_free must free. Some
// requests take long, so do not call this on the main thread.
char *_Nonnull nscript_call(const char *_Nonnull request);
void nscript_free(char *_Nullable answer);

// A touch on the picture. phase: 0 down, 1 moved, 2 up, 3 cancelled. The place is in pixels
// of the phone, from the corner of the layer.
void nscript_touch(uint64_t game, int32_t phase, int32_t finger, float x, float y);

// Shows the game on a CAMetalLayer of this size in pixels. scale is the number of pixels in a
// point. Call it again when the size changes, and with NULL before the layer goes away. When
// it returns, the old layer is no longer used.
void nscript_set_layer(uint64_t game, void *_Nullable layer, uint32_t width, uint32_t height,
                       float scale);

#endif

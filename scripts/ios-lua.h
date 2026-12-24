// SPDX-License-Identifier: GPL-2.0-or-later

// Lua 5.1 calls `system`, which iPhones do not have. Games cannot start programs anyway.
#include <stdlib.h>
#define system(command) (-1)

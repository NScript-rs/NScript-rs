#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# Installs packages on the Linux machines of GitHub, whose mirror sometimes stops answering.
set -eu
slow="-o Acquire::http::Timeout=20 -o Acquire::Retries=3"
for limit in 60 120 600; do
    # shellcheck disable=SC2086
    if sudo timeout $limit apt-get $slow update && sudo timeout 600 apt-get $slow install -y "$@"; then
        exit 0
    fi
done
exit 1

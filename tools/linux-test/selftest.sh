#!/bin/sh
# The tests of what sends and receives shared screens, on this PC's own network connection.
cd "$(dirname "$0")" || exit 1
if ./relay-tests; then
    echo "Good: direct connections work on this PC."
else
    echo "Something is wrong. Please keep what it says above." >&2
    exit 1
fi

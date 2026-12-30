#!/bin/sh
set -eu
while [ "$1" != -- ]; do shift; done
state=$2
cat >/dev/null
case "$state" in
    delayed)
        test "$3" = "sh -s -- 10"
        echo "RR_READY Darwin"
        echo RR_END
        sleep 9
        echo Darwin
        echo RR_END
        exit ;;
    stalled)
        test "$3" = "sh -s -- 3600"
        echo "RR_READY Linux"
        echo RR_END
        exec sleep 30 ;;
esac
test "$3" = "sh -s -- ${EXPECTED_INTERVAL:-2}"
if [ ! -f "$state" ]; then
    echo "Permission denied" >&2
    echo "$$" > "$state"
    exit 255
fi
echo "$$" >> "$state"
echo "RR_READY Linux"
echo RR_END
echo Linux
echo 'cpu 1 2 3 4 5'
echo RR_END
exec sleep 30

#!/bin/sh
set -eu
for option in -T -oBatchMode=yes -oConnectTimeout=5 -oStrictHostKeyChecking=yes \
    -oClearAllForwardings=yes -oUpdateHostKeys=no -x -oForwardAgent=no \
    -oControlMaster=no -S none --; do
    test "$1" = "$option"
    shift
done
state=$1
cat >/dev/null
case "$state" in
    malformed)
        printf 'RR_READY Linux\nRR_END\nLinux\ncpu broken\nRR_END\n'
        exit ;;
    delayed)
        test "$2" = "sh -s -- 10"
        echo "RR_READY Darwin"
        echo RR_END
        sleep 9
        echo Darwin
        echo RR_END
        exit ;;
    stalled)
        test "$2" = "sh -s -- 3600"
        echo "RR_READY Linux"
        echo RR_END
        exec sleep 30 ;;
esac
test "$2" = "sh -s -- ${EXPECTED_INTERVAL:-2}"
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

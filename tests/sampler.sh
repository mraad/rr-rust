#!/bin/sh
set -eu
set -- 5
uname() { echo Darwin; }
date() {
  if [ -z "${started:-}" ]; then echo 0; else echo "$elapsed"; fi
}
top() { return 1; }
sleep() { echo "wait $1"; }
sample() {
  sed 's/while :; do/for round in 1; do/' src/sample.sh
}
check_failure() {
  elapsed=$1
  expected=
  if [ "$2" -gt 0 ]; then expected="
wait $2"; fi
  set -- 5
  result=$(sample | (eval "$(cat)"))
  test "$result" = "RR_READY Darwin
RR_END
Darwin$expected
RR_END"
}
check_failure 0 5
top() { echo "CPU usage: first"; }
check_failure 0 5
top() { echo "CPU usage: first"; return 1; }
check_failure 0 5

check_failure 3 2
check_failure 5 0
elapsed=0

top() { echo "CPU usage: first"; echo "CPU usage: $4"; }
vm_stat() { :; }
sysctl() { :; }
ioreg() { echo '"Device Utilization %"'; }
result=$(sample | (eval "$(cat)"))
test "$result" = 'RR_READY Darwin
RR_END
Darwin
CPU usage: 5
"Device Utilization %"
RR_END'
if (sleep() { return 1; }; top() { return 1; }; eval "$(sample)") >/dev/null; then exit 1; fi

uname() { echo Linux; }
# Substitute a fixture for the device counter without touching /sys.
linux_sample() {
  set -- 5
  sample | sed 's|nvidia-smi|mock_gpu|; s|/proc/stat|tests/fixtures/linux|; s|/proc/meminfo|tests/fixtures/linux|; s|for file in /sys/.*; do|for file in tests/fixtures/load; do|' | (eval "$(cat)")
}
mock_gpu() { echo "GPU, [N/A], [N/A], [N/A]"; }
linux_sample | grep -qx 'Jetson 456'
mock_gpu() { echo "ExampleGPU, 0, [N/A], [N/A]"; }
result=$(linux_sample)
printf '%s\n' "$result" | grep -Fxq 'GPU ExampleGPU, 0, [N/A], [N/A]'
if printf '%s\n' "$result" | grep -q '^Jetson '; then exit 1; fi
mock_gpu() { return 1; }
linux_sample | grep -qx 'Jetson 456'
linux_sample | grep -qx 'wait 5'
mock_gpu() { echo "A, N/A, 512, 1024"; echo "B, N/A, 64, 256"; }
result=$(linux_sample)
for line in 'Jetson 456' 'GPU A, N/A, 512, 1024' 'GPU B, N/A, 64, 256'; do
  printf '%s\n' "$result" | grep -qx "$line"
done
sleep() { return 1; }
if linux_sample >/dev/null; then exit 1; fi

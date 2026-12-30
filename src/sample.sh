export LC_ALL=C
interval=$1
os=$(uname -s)
printf 'RR_READY %s\nRR_END\n' "$os" || exit 1
while :; do
  echo "$os"
  case "$os" in
  Linux)
    grep '^cpu' /proc/stat
    grep -E '^(MemTotal|MemAvailable):' /proc/meminfo
    gpu=$(nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total --format=csv,noheader,nounits 2>/dev/null) || gpu=
    if [ -n "$gpu" ]; then printf '%s\n' "$gpu" | sed 's/^/GPU /'; fi
    if ! printf '%s\n' "$gpu" | awk -F, 'NF>=4 && $(NF-2) ~ /^ *[0-9]+([.][0-9]+)? *$/ && $(NF-2)+0<=100 {ok=1} END {exit !ok}'; then
      for file in /sys/devices/platform/*gpu*/load /sys/devices/*gpu*/load; do
        if [ -r "$file" ] && read -r load < "$file"; then
          case "$load" in ""|*[!0-9]*) continue ;; esac
          if [ "$load" -le 1000 ]; then echo "Jetson $load"; break; fi
        fi
      done
    fi
    ;;
  Darwin)
    started=$(date +%s) || exit 1
    # The first reading establishes the baseline for the second.
    if readings=$(top -l 2 -s "$interval" -n 0 2>/dev/null) &&
       cpu=$(printf '%s\n' "$readings" | awk '/^CPU usage:/ {n++; last=$0} END {if (n != 2) exit 1; print last}'); then
      echo "$cpu"
      vm_stat
      sysctl hw.memsize
      ioreg -r -c AGXAccelerator | grep -m1 '"Device Utilization %"'
    else
      ended=$(date +%s) || exit 1
      remaining=$((interval - (ended - started)))
      if [ "$remaining" -gt "$interval" ]; then remaining=$interval; fi
      if [ "$remaining" -gt 0 ]; then sleep "$remaining" || exit 1; fi
    fi
    ;;
  *) exit 1 ;;
  esac
  echo RR_END || exit
  if [ "$os" = Linux ]; then sleep "$interval" || exit 1; fi
done

export SO_DO=$dir/so-do

map() {
  rm -f "$dir/so-do" && touch "$dir/so-do.hoi"
  for _ in $(seq 40); do [ -s "$dir/so-do" ] && return; sleep 0.05; done
}
spot_of() {
  map && awk -F'\t' -v name="$1" -v row="${2:-}" -v nth="${3:-1}" '
    $1 == "hộp" { n = rows = 0; found = spare = "" }
    $1 ~ /^(trị|cụt|tràn|che|thiếu|sáng|chữ|khối|trang|khung|hộp)$/ { next }
    row == "-" ? $3 != "" : row != "" && $3 != row { next }
    $1 == "dòng" ? $2 != name : $1 == "chỉnh" ? $2 != name && $3 != name : $2 != name { next }
    $1 == "dòng" { line = $4 " " $5 " " $6 * 0.6 " " $7; if (++rows == nth) spare = line; next }
    ++n == nth { found = $4 " " $5 " " $6 " " $7 }
    END { print found ? found : spare }' "$dir/so-do"
}
value_of() { map && awk -F'\t' -v row="$1" '$1 == "trị" && $3 == row { print $2; exit }' "$dir/so-do"; }
chosen() { map && awk -F'\t' -v name="$1" '$1 == "trị" && $2 == name { found = 1 } END { print found ? "chọn" : "không" }' "$dir/so-do"; }
on() { pull "$1" 0.5 "${2:-500}" "${3:-}" "${4:-1}"; }
pull() {
  read -r at_x at_y at_w at_h < <(spot_of "$1" "${4:-}" "${5:-1}")
  [ -n "$at_x" ] || { echo "HỎNG không thấy \"$1\"" && return 1; }
  read -r at_x at_y < <(awk -v x="$at_x" -v y="$at_y" -v w="$at_w" -v h="$at_h" -v s="$2" 'BEGIN { printf "%d %d\n", x + w * s, y + h / 2 }')
  click "$at_x" "$at_y" "${3:-500}"
}
pick() {
  read -r at_x at_y < <(map && awk -F'\t' -v kind="$1" -v nth="$2" '$1 == "hộp" { n = 0 } $1 == kind && ++n == nth { found = sprintf("%d %d", $4 + $6 / 2, $5 + $7 / 2) } END { print found }' "$dir/so-do")
  click "$at_x" "$at_y" "${3:-500}"
}
place_of() { map && awk -F'\t' -v kind="$1" -v name="$2" '$1 == kind && $2 == name { printf "%d %d %d %d\n", $4, $5, $6, $7; exit }' "$dir/so-do"; }

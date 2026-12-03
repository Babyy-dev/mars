# mars-vpn's root scripts (vpn-killswitch, vpn-lan) source this: what counts as local, and how
# a profile (/etc/wireguard/NAME.conf) is named and read.
lan4=(10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 224.0.0.0/4 255.255.255.255/32)
lan6=(fc00::/7 fe80::/10 ff00::/8)
profile_name='^[A-Za-z0-9_=+.-]{1,15}$'
fwmark_number='^(0x[0-9a-f]+|[0-9]+)$'

# config_values KEY FILE: every value of KEY in a profile, one per line, comma lists split
config_values() {
  local key value
  while IFS='=' read -r key value || [ -n "$key" ]; do
    key=${key//[[:space:]]/} value=${value%%#*} value=${value//[[:space:]]/}
    [ "${key,,}" = "$1" ] || continue
    tr ',' '\n' <<<"$value"
  done <"$2"
}

#!/bin/bash
# GEÇİCİ: aynı makinede ayrı bir ağda duran "telefon".
ic="sudo ip netns exec tel"
dene() { # ad adres
  if $ic timeout 5 bash -c "exec 3<>/dev/tcp/$2/22; head -c 7 <&3" 2>/dev/null | grep -q SSH; then echo "  $1: AÇIK"; else echo "  $1: KAPALI"; fi
}
case $1 in
hazirla)
  sudo ip netns add tel; sudo ip link add vtel type veth peer name eth0 netns tel
  sudo ip addr add 10.200.0.1/24 dev vtel; sudo ip -6 addr add fd00:200::1/64 dev vtel nodad; sudo ip link set vtel up
  $ic ip link set lo up; $ic ip addr add 10.200.0.2/24 dev eth0; $ic ip -6 addr add fd00:200::2/64 dev eth0 nodad; $ic ip link set eth0 up
  command -v firewall-cmd >/dev/null && sudo firewall-cmd --get-active-zones
  sleep 2; dene "SSH dışarıdan" 10.200.0.1; dene "SSH dışarıdan (IPv6)" fd00:200::1 ;;
al) # Nova'nın ekrana yazdığı ayar
  sed -n '/^\[Interface\]/,/^PersistentKeepalive/p' nova-cikti.txt > "$2.conf"; grep -v PrivateKey "$2.conf"
  grep -c '▀\|█\|▄' nova-cikti.txt ;;
bagla)
  grep -v ^Address "$2.conf" > wg.tmp; adres=$(awk '/^Address/ {print $3}' "$2.conf")
  $ic ip link add wg0 type wireguard; $ic wg setconf wg0 wg.tmp; $ic ip addr add "$adres" dev wg0; $ic ip link set wg0 up
  ag=$(awk '/^AllowedIPs/ {print $3}' "$2.conf"); $ic ip route add "$ag" dev wg0
  $ic ping -c 3 -W 2 "${ag%/32}" | tail -2; sudo wg show nova latest-handshakes | awk '{print "  el sıkışma:", $2 > 0}' ;;
ayril) $ic ip link delete wg0 ;;
sina)
  ag=$(cat /etc/nova/net/range 2>/dev/null).1
  dene "SSH dışarıdan" 10.200.0.1; dene "SSH dışarıdan (IPv6)" fd00:200::1; dene "SSH özel ağdan" "$ag" ;;
kalan)
  ls -la /etc/nova /etc/nova/net /etc/wireguard /etc/caddy /etc/caddy/nova 2>&1 | grep -v ' \.\.\?$'
  ls /etc/systemd/system | grep nova; sudo cat /etc/nova/site-made /etc/nova/net/made /etc/nova/net/closed 2>/dev/null
  command -v ufw >/dev/null && sudo ufw status
  command -v firewall-cmd >/dev/null && { sudo firewall-cmd --list-all; sudo firewall-cmd --permanent --list-all; sudo firewall-cmd --zone=trusted --list-all; }
  command -v getenforce >/dev/null && { getenforce; getsebool httpd_can_network_connect; sudo ausearch -m avc -ts today 2>/dev/null | tail -5; sudo semanage port -l | grep ^http_port_t; systemctl status caddy --no-pager | head -4; }
  systemctl is-active caddy; systemctl is-enabled caddy; ip -br link ;;
siteler)
  for h in bir.localhost iki.localhost; do
    echo "  $h içeriden: $(curl -sk -m 5 -o /dev/null -w '%{http_code}' https://$h)"
    for k in 443:https 80:http; do
      echo "  $h dışarıdan ${k#*:}: $($ic curl -sk -m 5 -o /dev/null -w '%{http_code} %{redirect_url}' --resolve "$h:${k%:*}:10.200.0.1" "${k#*:}://$h")"
    done
  done; true ;;
esac

# Nova: sunucu ile kendi cihazların arasında WireGuard ağı. Cihazlar bu
# ağdan yalnızca sunucuya ulaşır; internetleri eskisi gibi kendi yolundan gider.
set -eu
umask 077

conf=/etc/wireguard/nova.conf
# Gizli olmayan kayıtlar; Nova durumu buradan okur.
net=/etc/nova/net
made=$net/made
closed=$net/closed

keep() {
    (umask 022 && cat >"$net/$1")
}

note() {
    grep -qxF "$1" "$2" 2>/dev/null || (umask 022 && echo "$1" >>"$2")
}

has_ufw() {
    command -v ufw >/dev/null
}

has_firewalld() {
    command -v firewall-cmd >/dev/null && firewall-cmd -q --state 2>/dev/null
}

# Ağ kartlarının durduğu bölgeler ve yeni kartın gideceği.
zones() {
    {
        firewall-cmd --get-default-zone
        firewall-cmd --get-active-zones | grep -v '^[[:space:]]' | awk '{ print $1 }'
    } | sort -u
}

# Kural hem şimdi hem yeniden başlayınca geçerli olsun. Biri olmasa da öbürü
# denenir: geri alırken yarısı kalmasın.
both() {
    failed=
    firewall-cmd -q --permanent "$@" || failed=yes
    firewall-cmd -q "$@" || failed=yes
    [ -z "$failed" ]
}

check() {
    if [ -e "$conf" ] && [ ! -d "$net" ]; then
        echo "$conf is already there and was not written by Nova." >&2
        exit 4
    fi
    # Bazı kiralık sanal makinelerin çekirdeği bunu desteklemez.
    if ip link add nova-try type wireguard; then
        ip link delete nova-try
    else
        exit 3
    fi
}

free_range() {
    used=$(
        ip -4 route show table all
        ip -4 addr
    )
    for range in 10.86.77 10.97.53 10.143.21 192.168.247; do
        if ! echo "$used" | grep -qF "$range."; then
            echo "$range"
            return
        fi
    done
    return 1
}

free_port() {
    for port in 51820 51821 51822 51823; do
        if [ -z "$(ss -Hlun "sport = :$port")" ]; then
            echo "$port"
            return
        fi
    done
    return 1
}

# `||` içinde çağrılan işlevde `set -e` çalışmaz; her adım kendisi döner.
open_doors() {
    port=$(cat "$net/port")
    if has_ufw; then
        note ufw "$made"
        ufw allow "$port/udp" comment 'Nova: private network' || return 1
        ufw allow in on nova comment 'Nova: private network' || return 1
    fi
    if has_firewalld; then
        note firewalld "$made"
        both --zone=trusted --change-interface=nova || return 1
        for zone in $(zones); do
            [ "$zone" != trusted ] || continue
            ! firewall-cmd -q --permanent --zone="$zone" --query-port="$port/udp" || continue
            note "port $zone" "$made"
            both --zone="$zone" --add-port="$port/udp" || return 1
        done
    fi
}

close_doors() {
    port=$(cat "$net/port")
    if grep -qx ufw "$made" 2>/dev/null; then
        ufw delete allow "$port/udp" || true
        ufw delete allow in on nova || true
    fi
    if grep -qx firewalld "$made" 2>/dev/null; then
        both --zone=trusted --remove-interface=nova || true
        for zone in $(awk '$1 == "port" { print $2 }' "$made"); do
            both --zone="$zone" --remove-port="$port/udp" || true
        done
    fi
}

on() {
    install -d -m 755 "$net"
    echo "$1" | keep host
    new=
    if [ ! -f "$conf" ]; then
        new=yes
        range=$(free_range)
        port=$(free_port)
        echo "$range" | keep range
        echo "$port" | keep port
        : | keep devices
        install -d -m 700 /etc/wireguard
        printf '[Interface]\nAddress = %s.1/24\nListenPort = %s\nPrivateKey = %s\n' \
            "$range" "$port" "$(wg genkey)" >"$conf"
    fi
    if ! systemctl enable wg-quick@nova || ! systemctl restart wg-quick@nova || ! open_doors; then
        # Çalışan bir ağın cihazları silinmez.
        [ -z "$new" ] || off
        exit 5
    fi
}

# Telefon ya da bilgisayar için tek kullanımlık ayar. Gizli anahtarı yalnızca
# burada görünür, sunucuda saklanmaz.
add() {
    if grep -q "^$1 " "$net/devices"; then
        echo "$1 is already in the network." >&2
        exit 6
    fi
    range=$(cat "$net/range")
    number=2
    while grep -q " $range\.$number " "$net/devices"; do
        number=$((number + 1))
    done
    [ "$number" -lt 255 ]
    private=$(wg genkey)
    public=$(echo "$private" | wg pubkey)
    host=$(cat "$net/host")
    case $host in *:*) host="[$host]" ;; esac
    config=$(
        echo '[Interface]'
        echo "PrivateKey = $private"
        echo "Address = $range.$number/32"
        echo
        echo '[Peer]'
        echo "PublicKey = $(awk '$1 == "PrivateKey" { print $3 }' "$conf" | wg pubkey)"
        echo "Endpoint = $host:$(cat "$net/port")"
        echo "AllowedIPs = $range.1/32"
        echo 'PersistentKeepalive = 25'
    )
    wg set nova peer "$public" allowed-ips "$range.$number/32"
    printf '\n# %s\n[Peer]\nPublicKey = %s\nAllowedIPs = %s/32\n' \
        "$1" "$public" "$range.$number" >>"$conf"
    (umask 022 && echo "$1 $range.$number $public" >>"$net/devices")
    printf '\n%s\n\n' "$config"
    echo "$config" | qrencode -t ansiutf8 -m 1 -l L
    printf '\n%s: ssh %s.1\n' "$1" "$range"
}

remove() {
    public=$(awk -v name="$1" '$1 == name { print $3 }' "$net/devices")
    [ -n "$public" ] || return 0
    # Son cihaz da giderse sunucuya girecek kimse kalmazdı.
    if [ -f "$closed" ] && [ "$(wc -l <"$net/devices")" -lt 2 ]; then
        echo 'SSH is closed to the internet and this is the last device.' >&2
        exit 7
    fi
    wg set nova peer "$public" remove || true
    awk -v name="$1" '
        $0 == "# " name { gone = 1; next }
        gone && $0 == "" { gone = 0 }
        !gone { print }
    ' "$conf" >"$conf.new"
    cat "$conf.new" >"$conf"
    rm -f "$conf.new"
    awk -v name="$1" '$1 != name' "$net/devices" >"$net/devices.new"
    cat "$net/devices.new" >"$net/devices"
    rm -f "$net/devices.new"
}

# Yeni OpenSSH ayar adlarını büyük harfle başlatarak yazar.
ssh_ports() {
    [ -d /run/sshd ] || install -d -m 755 /run/sshd
    sshd -T | awk 'tolower($1) == "port" { print $2 }'
}

# Dünyanın iki yarısı: ufw, sahibinin koyduğu `allow 22/tcp` dururken aynı
# kapıya `deny 22/tcp` eklemez, başka adresli kuralı ekler. IPv6 ufw'de kapalıysa
# o yoldan zaten kimse giremez.
everyone() {
    echo 0.0.0.0/1
    echo 128.0.0.0/1
    if [ -e /proc/net/if_inet6 ] && grep -qix 'IPV6=.\?yes.\?' /etc/default/ufw; then
        echo ::/1
        echo 8000::/1
    fi
}

# Kapatmadan önce: bir cihaz az önce bu ağdan bağlanmış olmalı.
ready() {
    last=$(wg show nova latest-handshakes | awk '$2 > last { last = $2 } END { print last + 0 }')
    if [ "$(($(date +%s) - last))" -gt 180 ]; then
        echo 'No device has connected in the last three minutes.' >&2
        exit 8
    fi
    if ! has_firewalld && ! { has_ufw && ufw status | grep -q '^Status: active'; }; then
        echo 'Neither ufw nor firewalld is running.' >&2
        exit 9
    fi
    [ -n "$(ssh_ports)" ]
}

shut() {
    range=$(cat "$net/range")
    for port in $(ssh_ports); do
        if has_firewalld; then
            for zone in $(zones); do
                for rule in \
                    "family=\"ipv4\" source NOT address=\"$range.0/24\"" \
                    'family="ipv6"'; do
                    rule="rule priority=\"-100\" $rule port port=\"$port\" protocol=\"tcp\" drop"
                    note "$zone $rule" "$closed"
                    both --zone="$zone" --add-rich-rule="$rule"
                done
            done
        else
            for from in $(everyone); do
                note "ufw $port $from" "$closed"
                ufw prepend deny from "$from" to any port "$port" proto tcp \
                    comment 'Nova: SSH only from the private network'
            done
            # Ağın izni, yasağın üstünde durmalı.
            ufw delete allow in on nova
            ufw prepend allow in on nova comment 'Nova: private network'
        fi
    done
}

open() {
    [ -f "$closed" ] || return 0
    while read -r where what; do
        if [ "$where" = ufw ]; then
            ufw delete deny from "${what#* }" to any port "${what%% *}" proto tcp </dev/null || true
        else
            both --zone="$where" --remove-rich-rule="$what" </dev/null || true
        fi
    done <"$closed"
    rm -f "$closed"
}

off() {
    open
    systemctl stop 'nova-ssh-back.*'
    rm -f /etc/systemd/system/timers.target.wants/nova-ssh-back.timer \
        /etc/systemd/system/nova-ssh-back.timer /etc/systemd/system/nova-ssh-back.service
    systemctl daemon-reload
    systemctl disable --now wg-quick@nova || true
    [ ! -f "$net/port" ] || close_doors
    rm -f "$conf" "$net/host" "$net/range" "$net/port" "$net/devices" "$made"
    rmdir "$net"
    rm -f /etc/nova/private-net
}

case $1 in
    check) check ;;
    on) on "$2" ;;
    # Ağ yeniden kurulurken var olan cihazların yanına yenisi eklenmez.
    first) [ -s "$net/devices" ] || add "$2" ;;
    add) add "$2" ;;
    remove) remove "$2" ;;
    ready) ready ;;
    close) shut ;;
    open) open ;;
    off) off ;;
esac

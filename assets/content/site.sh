# Nova: alan adını bu makinedeki programa bağlar; sertifikayı Caddy alır.
# Her sitenin ayarı /etc/caddy/nova altında kendi dosyasındadır.
set -eu
umask 022

main=/etc/caddy/Caddyfile
sites=/etc/caddy/nova
line="import $sites/*.caddy"
# Nova'nın değiştirdikleri; son site kalkınca geri alınır.
made=/etc/nova/site-made

note() {
    grep -qxF "$1" "$made" 2>/dev/null || echo "$1" >>"$made"
}

noted() {
    grep -qxF "$1" "$made" 2>/dev/null
}

published() {
    for file in "$sites"/*.caddy; do
        [ ! -e "$file" ] || return 0
    done
    return 1
}

# 80 ve 443 numaralı kapılar Caddy'den başkasında mı?
doors() {
    others=$(ss -Hltnp '( sport = :80 or sport = :443 )' | grep -v '"caddy"' || true)
    if command -v docker >/dev/null; then
        others="$others
$(docker ps --format '{{.Names}} {{.Ports}}' 2>/dev/null | grep -E ':(80|443)->' || true)"
    fi
    if [ "${others#?}" ]; then
        echo "$others" >&2
        exit 3
    fi
    # Yarım kalmış bir denemenin yazdıkları artık doğru olmayabilir.
    published || rm -f "$made"
    # Kapalı duran ya da hiç olmayan Caddy'yi Nova açacaktır.
    if ! systemctl -q is-active caddy && ! systemctl -q is-enabled caddy 2>/dev/null; then
        note started
    fi
}

# Program bu makineden açılabiliyor mu?
program() {
    here=$(ss -Hltn "sport = :$1" | awk '{ print $4 }')
    for at in $here; do
        case $at in
            127.* | 0.0.0.0:* | '*:'* | '[::]:'* | '[::1]:'*) return ;;
        esac
    done
    echo "Nothing on this machine answers at localhost:$1." >&2
    exit 4
}

name() {
    if ! getent ahosts "$1"; then
        echo "$1 does not lead to any address yet." >&2
        exit 5
    fi
}

# Ayarı Caddy'nin kendi hesabı dener: root'un açtığı günlük dosyasına Caddy
# sonradan yazamazdı.
works() {
    user=$(systemctl show --property=User --value caddy)
    runuser -u "${user:-root}" -- env HOME=/var/lib/caddy \
        caddy validate --adapter caddyfile --config "$main"
}

renew() {
    if systemctl -q is-active caddy; then
        systemctl reload caddy
    else
        # `enable --now` açılamayan servis için de 0 dönebiliyor.
        systemctl enable caddy && systemctl start caddy
    fi
}

complaint() {
    journalctl -u caddy --since -2min --no-pager -o cat | grep '"error"' | tail -n 3 >&2 || true
}

# `&&` içinde çağrılan işlevde `set -e` çalışmaz; her adım kendisi döner.
open_doors() {
    if command -v ufw >/dev/null; then
        if ! grep -q '^### tuple ### allow tcp 80,443 0.0.0.0/0 any 0.0.0.0/0 in' /etc/ufw/user.rules 2>/dev/null; then
            ufw allow 80,443/tcp comment 'Nova: HTTPS' || return 1
            note ufw
        fi
    fi
    if command -v firewall-cmd >/dev/null && firewall-cmd -q --state 2>/dev/null; then
        for service in http https; do
            firewall-cmd -q --permanent --query-service=$service && continue
            note "firewalld $service"
            firewall-cmd -q --permanent --add-service=$service || return 1
            firewall-cmd -q --add-service=$service || return 1
        done
    fi
    # SELinux web sunucusunu başka programlara bağlatmaz.
    if command -v getsebool >/dev/null && getsebool httpd_can_network_connect 2>/dev/null | grep -q 'off$'; then
        setsebool -P httpd_can_network_connect 1 || return 1
        note selinux
    fi
    # Fedora ve Tumbleweed'de Caddy kendi yönetim kapısını (2019) da açamaz.
    if command -v semanage >/dev/null && semanage port -l >/dev/null 2>&1; then
        for door in 'tcp 2019' 'udp 443'; do
            number=${door#* }
            ! semanage port -l | grep "^http_port_t *${door% *} " | grep -qw "$number" || continue
            semanage port -a -t http_port_t -p "${door% *}" "$number" || continue
            note "door $door"
        done
    fi
}

close_doors() {
    if noted ufw; then
        ufw delete allow 80,443/tcp || true
    fi
    for service in http https; do
        noted "firewalld $service" || continue
        firewall-cmd -q --permanent --remove-service=$service || true
        firewall-cmd -q --remove-service=$service || true
    done
    if noted selinux; then
        setsebool -P httpd_can_network_connect 0 || true
    fi
    for door in 'tcp 2019' 'udp 443'; do
        noted "door $door" || continue
        semanage port -d -t http_port_t -p "${door% *}" "${door#* }" || true
    done
}

on() {
    file=$sites/$1.caddy
    mkdir -p "$sites"
    before=
    [ ! -f "$file" ] || before=$(cat "$file")
    cp -p "$main" "$main.nova-before"
    cat >"$file" <<END
$1 {
	reverse_proxy localhost:$2
}
END
    if ! grep -qxF "$line" "$main"; then
        # Geri alınca dosya satır sonuyla biter; özeti de öyle alınır.
        [ -z "$(tail -c 1 "$main")" ] || echo >>"$main"
        note "main $(cksum <"$main")"
        printf '# Nova\n%s\n' "$line" >>"$main"
    fi
    if works && open_doors && renew; then
        rm -f "$main.nova-before"
        return
    fi
    complaint
    # Caddy'nin açık siteleri eskisi gibi kalsın.
    cat "$main.nova-before" >"$main"
    rm -f "$main.nova-before"
    if [ -n "$before" ]; then
        printf '%s\n' "$before" >"$file"
    else
        rm -f "$file"
    fi
    if systemctl -q is-active caddy; then
        systemctl reload caddy || true
    fi
    last
    exit 6
}

# Sertifikanın gelmesi genellikle birkaç saniye sürer.
wait_for() {
    for _ in $(seq 60); do
        if [ -n "$(find /var/lib/caddy -name "$1.crt" 2>/dev/null)" ]; then
            echo "https://$1"
            return
        fi
        sleep 1
    done
    complaint
    exit 7
}

# Son site de kalktıysa Nova'nın öbür değiştirdikleri de geri alınır.
last() {
    ! published || return 0
    if [ -f "$main" ] && grep -qxF "$line" "$main"; then
        awk -v line="$line" '
            $0 == line { kept = 0; next }
            kept { print "# Nova"; kept = 0 }
            $0 == "# Nova" { kept = 1; next }
            { print }
        ' "$main" >"$main.nova-after"
        cat "$main.nova-after" >"$main"
        rm -f "$main.nova-after"
    fi
    # Bu sırada Caddy'ye kendi sitesini ekleyenin Caddy'si kapatılmaz.
    if noted started && noted "main $(cksum <"$main")"; then
        systemctl disable --now caddy || true
    elif systemctl -q is-active caddy; then
        systemctl reload caddy || true
    fi
    close_doors
    [ ! -d "$sites" ] || rmdir "$sites"
    rm -f "$made" /etc/nova/site
}

off() {
    rm -f "$sites/$1.caddy"
    last
    if [ -d "$sites" ] && systemctl -q is-active caddy; then
        systemctl reload caddy
    fi
}

case $1 in
    doors) doors ;;
    program) program "$2" ;;
    name) name "$2" ;;
    on) on "$2" "$3" ;;
    wait) wait_for "$2" ;;
    off) off "$2" ;;
esac

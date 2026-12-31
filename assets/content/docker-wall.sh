# Nova: Docker'ın açtığı kapılar da ufw'nin izinlerine uysun.
# Kuralları /etc/ufw altından okur; ufw değişince yeniden çalışır.
set -eu

words() {
    # ufw: eylem tür kapı hedef kapı kaynak [uygulamalar] yön
    set -f
    grep '^### tuple ###' "$1" 2>/dev/null | while read -r _ _ _ act proto dport dst _ src rest; do
        case $act in
            allow* | limit*) to=RETURN ;;
            deny* | reject*) to=DROP ;;
            *) continue ;;
        esac
        way=${rest%% comment=*}
        way=${way##* }
        rule=
        case $way in
            in) ;;
            in_*) rule="$rule -i ${way#in_}" ;;
            *) continue ;;
        esac
        case $src in 0.0.0.0/0 | ::/0 | any) ;; *) rule="$rule -s $src" ;; esac
        rule="$rule -m conntrack --ctstate DNAT"
        case $dst in 0.0.0.0/0 | ::/0 | any) ;; *) rule="$rule --ctorigdst $dst" ;; esac
        if [ "$dport" = any ]; then
            [ "$proto" = any ] || rule="-p $proto$rule"
            echo "-A NOVA-DOCKER $rule -j $to"
            continue
        fi
        [ "$proto" = any ] && proto='tcp udp'
        for one in $proto; do
            for port in $(echo "$dport" | tr , ' '); do
                echo "-A NOVA-DOCKER -p $one$rule --ctorigdstport $port -j $to"
            done
        done
    done
}

bridges() {
    # Adı br- ile başlayıp Docker'ın olmayan köprü varsa ağlar tek tek yazılır.
    all=br-+
    known=
    for path in /sys/class/net/br-*; do
        [ -e "$path" ] || continue
        name=${path##*/}
        case ${name#br-} in
            *[!0-9a-f]*) all= ;;
            *) known="$known $name" ;;
        esac
    done
    echo "${all:-$known} docker0 docker_gwbridge"
}

rules() {
    echo '*filter'
    echo ':NOVA-DOCKER - [0:0]'
    if [ "$1" = on ]; then
        echo '-A NOVA-DOCKER -m conntrack --ctstate RELATED,ESTABLISHED -j RETURN'
        echo '-A NOVA-DOCKER -m conntrack ! --ctstate DNAT -j RETURN'
        for name in $(bridges); do echo "-A NOVA-DOCKER -i $name -j RETURN"; done
        words "$2"
        grep -q '^DEFAULT_INPUT_POLICY="ACCEPT"' /etc/default/ufw || echo '-A NOVA-DOCKER -j DROP'
    fi
    echo COMMIT
}

if [ "${1:-on}" != off ]; then
    # Bu ikisinde aynı işi başkası yapar; kurallar birbirini bozardı.
    if grep -q DOCKER-USER /etc/ufw/after.rules 2>/dev/null; then
        echo 'Rules that do this are already in /etc/ufw/after.rules.' >&2
        exit 3
    fi
    if grep -q '"firewall-backend"[[:space:]]*:[[:space:]]*"nftables"' /etc/docker/daemon.json 2>/dev/null; then
        echo 'Docker uses nftables for its rules; this script is for iptables.' >&2
        exit 4
    fi
    if [ "${1:-on}" = check ]; then
        exit 0
    fi
fi

for table in iptables ip6tables; do
    case $table in ip6*) kind=6 ;; *) kind= ;; esac
    command -v "$table" >/dev/null || continue
    [ -z "$kind" ] || "$table" -w -L -n >/dev/null 2>&1 || continue
    if [ "${1:-on}" = off ]; then
        "$table" -w -D DOCKER-USER -j NOVA-DOCKER 2>/dev/null || true
        "$table" -w -F NOVA-DOCKER 2>/dev/null || true
        "$table" -w -X NOVA-DOCKER 2>/dev/null || true
        continue
    fi
    state=off
    grep -q '^ENABLED=yes' /etc/ufw/ufw.conf && state=on
    rules "$state" "/etc/ufw/user$kind.rules" | "$table-restore" -w --noflush
    "$table" -w -N DOCKER-USER 2>/dev/null || true
    "$table" -w -C DOCKER-USER -j NOVA-DOCKER 2>/dev/null || "$table" -w -I DOCKER-USER -j NOVA-DOCKER
done

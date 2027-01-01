# GEÇİCİ
export LC_ALL=C.UTF-8 PATH="$PWD:$PATH"; chmod +x nova
[ "$(uname)" = Darwin ] && export LC_ALL=en_US.UTF-8
oku() { python3 -c "import json,sys; d=json.load(sys.stdin); print('JSON tamam', {k:(v if not isinstance(v,(list,dict)) else len(v)) for k,v in d.items()} if isinstance(d,dict) else len(d))"; }
echo "== check"; nova check; echo "çıkış $?"; nova check --json | oku
echo "== update"; nova update; echo "çıkış $?"; nova update --json | oku
echo "== export"; nova export /tmp/l.toml --force; sed -n '/^apps/,/^\[/p' /tmp/l.toml | tr -d '\n'; echo
HOME=/tmp/baska nova import --dry-run /tmp/l.toml
echo "== satır"; for s in bash zsh fish; do command -v $s >/dev/null && python3 tools/deneme/satir.py $s; done
if [ -d /run/systemd/system ]; then echo "== servis"; python3 tools/deneme/alistir.py service; find ~/.config/systemd -name 'nova*'; fi

#!/bin/bash
# GEÇİCİ: resmî bulut kalıbını sanal makinede açar, Nova'nın işlerini dener.
set -e
ad=$1; url=$2
sudo apt-get update -qq; sudo apt-get install -y -qq qemu-system-x86 qemu-utils cloud-image-utils >/dev/null 2>&1
sudo chmod 666 /dev/kvm
case "$url" in */) f=$(curl -fsSL "$url" | grep -o 'Fedora-Cloud-Base-Generic-[0-9.-]*x86_64.qcow2' | head -1); url=$url$f;; esac
echo "$url"; curl -fsSL --retry 5 --retry-all-errors --retry-delay 20 -o /tmp/d.qcow2 "$url"; qemu-img resize /tmp/d.qcow2 30G
ssh-keygen -q -t ed25519 -N '' -f /tmp/k
cat > /tmp/u <<U
#cloud-config
users:
  - name: deneme
    sudo: ALL=(ALL) NOPASSWD:ALL
    shell: /bin/bash
    lock_passwd: true
    ssh_authorized_keys: ["$(cat /tmp/k.pub)"]
U
cloud-localds /tmp/s.img /tmp/u
qemu-system-x86_64 -enable-kvm -cpu host -m 6G -smp 4 -display none -daemonize -serial file:/tmp/serial \
  -drive file=/tmp/d.qcow2,if=virtio -drive file=/tmp/s.img,if=virtio,format=raw \
  -nic user,model=virtio-net-pci,hostfwd=tcp::2222-:22
S="ssh -i /tmp/k -p 2222 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 -o ServerAliveInterval=15 deneme@127.0.0.1"
bekle() { for i in $(seq 320); do $S true 2>/dev/null && return 0; sleep 2; done; tail -40 /tmp/serial; return 1; }
bekle
$S 'command -v cloud-init >/dev/null && sudo cloud-init status --wait >/dev/null 2>&1; cat /etc/os-release | head -3; uname -r; df -hT / | tail -1; id'
if [ $ad = arch ]; then $S 'sudo pacman -Syu --noconfirm 2>&1 | tail -3'; $S sudo reboot || true; sleep 15; bekle; fi
$S 'sudo sshd -T 2>&1 | grep -i "^port"; ssh -V'
tar -C "$PWD" -cf - dene tools/deneme | $S 'tar xf - && chmod +x dene'
bolum() { echo; echo "######## $1"; $S "export LC_ALL=C.UTF-8 AD=$ad; DENE=tools/deneme/$1.txt timeout 2400 ./dene --ignored --nocapture gercek_deneme 2>&1" || true; }
if [ -z "$YALNIZ" ]; then
bolum ag-1
echo "--- yeniden başlıyor"; $S sudo reboot || true; sleep 15; date; bekle; date; echo "dışarıdan yeniden girildi"
$S 'uptime; sudo systemctl list-timers --all | grep nova; ls /etc/systemd/system | grep nova'
bolum ag-2
fi
for b in site docker; do bolum $b; done

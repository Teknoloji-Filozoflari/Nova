h() { echo; echo "##### $*"; }
r() { h "$@"; "$@" 2>&1 | head -${N:-40}; echo "=> ${PIPESTATUS[0]}"; }
. /etc/os-release; echo "$PRETTY_NAME"
if command -v zypper >/dev/null; then
  r zypper --non-interactive refresh
  r zypper --non-interactive install --help
  for p in sudo openssh openssh-server firewalld fail2ban restic smartmontools ncdu btop docker docker-compose flatpak os-update zram-generator systemd-zram-service fwupd cups cups-browsed system-config-printer btrfsprogs curl git ufw unattended-upgrades google-authenticator-libpam libqrencode4 qrencode opi ffmpeg gstreamer-plugins-libav openSUSE-repos-NVIDIA nvidia-open-driver-G06-signed-kmp-default NetworkManager cockpit; do
    zypper -q --no-refresh info "$p" 2>/dev/null | grep -E '^(Name|Version|Repository)' | tr '\n' ' '; echo "[$p]"; done
  r zypper --non-interactive install -y sudo openssh-server firewalld fail2ban restic util-linux-systemd os-update
  N=200 r cat /usr/etc/sudoers; N=200 r cat /etc/sudoers
  r ls -la /etc/sudoers.d /usr/etc/sudoers.d; r getent group wheel
  r ls -la /etc/ssh /usr/etc/ssh /etc/ssh/sshd_config.d /usr/etc/ssh/sshd_config.d
  r grep -rn -i 'include\|passwordauth\|permitroot' /etc/ssh /usr/etc/ssh --include='*conf*'
  r rpm -ql os-update; N=200 r cat /usr/etc/os-update.conf; N=60 r cat /etc/os-update.conf
  r systemctl cat os-update.timer os-update.service
  r zypper --no-refresh lu; r zypper --no-refresh packages --unneeded; r zypper locks
  r zypper addlock restic; r zypper locks; N=8 r cat /etc/zypp/locks
  r zypper --non-interactive install restic; r zypper --non-interactive update restic; r zypper removelock restic
  r zypper --non-interactive install yok-boyle-paket; r zypper needs-rebooting
  r ls -la /run/reboot-needed /var/run/reboot-needed
  strings $(ls /usr/lib64/libzypp.so.* | head -1) 2>/dev/null | grep -i reboot | head; grep -a -o '[a-z/-]*reboot-needed[a-z.]*' /usr/lib64/libzypp.so.* | sort -u | head
  r ls -la /var/cache/zypp /var/cache/zypp/raw /var/cache/zypp/raw/repo-oss /var/cache/zypp/packages /var/cache/zypp/solv/repo-oss
  r zypper clean; r zypper --non-interactive verify; r rpm -qa --qf '%{SIZE} %{NAME}\n'
  time zypper --no-refresh lu >/dev/null
  r firewall-offline-cmd --list-all
  r ls /usr/lib/systemd/system-preset; r sh -c 'cat /etc/login.defs /usr/etc/login.defs 2>/dev/null | grep -v "^#" | grep -i "group\|home"'
  r ls /etc/zypp/locks /usr/lib/sysimage /etc/fail2ban/jail.d
elif command -v pacman >/dev/null; then
  r pacman -Sy
  for p in sudo openssh fail2ban restic cups cups-pk-helper system-config-printer fwupd nvidia nvidia-dkms nvidia-open nvidia-open-dkms gst-libav gst-plugins-ugly ffmpeg libva-mesa-driver intel-media-driver btrfs-progs networkmanager cups-pdf avahi; do pacman -Si "$p" 2>/dev/null | grep -E '^(Repository|Name|Version)' | tr -s ' ' | tr '\n' ' '; echo "[$p]"; done
  r pacman -S --noconfirm sudo btrfs-progs which
  N=200 r cat /etc/sudoers; r ls -la /etc/sudoers.d; r getent group wheel
  N=120 r cat /etc/pacman.conf; r pacman-conf IgnorePkg
elif command -v dnf >/dev/null; then
  r dnf --version
  r dnf versionlock list
  r dnf install -y 'dnf5-command(versionlock)'
  r dnf versionlock add bash; r dnf versionlock list; r dnf versionlock delete bash; N=30 r cat /etc/dnf/versionlock.toml
  for p in cups system-config-printer fwupd ffmpeg-free libavcodec-freeworld akmod-nvidia gstreamer1-plugin-openh264 mozilla-openh264 intel-media-driver sane-backends ipp-usb; do dnf -q info "$p" 2>/dev/null | grep -E '^(Name|Version|Repo)' | tr -s ' ' | tr '\n' ' '; echo "[$p]"; done
  r dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm
  r rpm -qf /etc/yum.repos.d/fedora-cisco-openh264.repo; r cat /etc/yum.repos.d/fedora-cisco-openh264.repo
  for p in ffmpeg libavcodec-freeworld akmod-nvidia xorg-x11-drv-nvidia-cuda; do dnf -q info "$p" 2>/dev/null | grep -E '^(Name|Version|Repo)' | tr -s ' ' | tr '\n' ' '; echo "[$p]"; done
  r dnf install -y ffmpeg-free; r dnf swap -y ffmpeg-free ffmpeg --allowerasing
else
  apt-get update -qq
  for p in ubuntu-restricted-addons ubuntu-restricted-extras libavcodec-extra gstreamer1.0-libav gstreamer1.0-plugins-ugly gstreamer1.0-plugins-bad cups system-config-printer printer-driver-all ipp-usb fwupd ubuntu-drivers-common nvidia-driver nvidia-detect firmware-linux btrfs-progs; do apt-cache policy "$p" | sed -n 1,3p | tr '\n' ' '; echo "[$p]"; done
  r apt-mark hold bash; r apt-mark showhold; r apt install --only-upgrade -y bash; r apt-mark unhold bash
  r cat /etc/apt/sources.list /etc/apt/sources.list.d/*
fi

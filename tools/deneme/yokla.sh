h() { echo; echo "##### $*"; }
r() { h "$@"; "$@" >/tmp/o 2>&1; c=$?; tail -${N:-40} /tmp/o; echo "=> $c"; }
N=300
. /etc/os-release; echo "$PRETTY_NAME"
zypper --non-interactive refresh >/dev/null
zypper --non-interactive install -y sudo openssh-server os-update >/dev/null 2>&1
r cat /usr/share/os-update/os-update.conf; r cat /usr/libexec/os-update; r cat /usr/share/doc/packages/os-update/README.md
r sh -c 'ls -la /etc/pam.d/sshd /usr/lib/pam.d/sshd; cat /etc/pam.d/sshd; echo ----; cat /usr/lib/pam.d/sshd'
r sh -c 'ls -la /etc/sudoers /usr/etc/sudoers /etc/sudoers.d; grep -v "^#" /etc/sudoers /usr/etc/sudoers | grep -i "target\|ALL\|include"'
r sh -c 'ls -la /etc/ssh /usr/etc/ssh /etc/ssh/sshd_config.d /usr/etc/ssh/sshd_config.d; grep -n -i "^include\|^usepam\|^kbd\|^password" /etc/ssh/sshd_config /usr/etc/ssh/sshd_config'
for p in ufw restic zram-generator docker docker-compose google-authenticator-libpam qrencode libqrencode4 ffmpeg gstreamer-plugins-libav gstreamer-plugins-ugly gstreamer-plugins-bad openSUSE-repos-Leap-NVIDIA openSUSE-repos-Tumbleweed-NVIDIA nvidia-open-driver-G07-signed-kmp-default nvidia-open-driver-G06-signed-kmp-default nvidia-video-G07 nvidia-compute-utils-G07 cups system-config-printer sane-airscan ipp-usb opi cockpit chrony fwupd systemd-zram-service systemd-resolved systemd-network NetworkManager snapper; do
 zypper --no-refresh -q se -x --type package "$p" >/dev/null 2>&1; echo "$p => $?"; done
r sh -c 'zypper --non-interactive install -y google-authenticator-libpam; rpm -ql google-authenticator-libpam | head -20'
r sh -c 'zypper --non-interactive install --dry-run openSUSE-repos-Leap-NVIDIA openSUSE-repos-Tumbleweed-NVIDIA | tail -30'
r sh -c 'zypper --non-interactive install opi; opi --help; opi -h codecs'
r sh -c 'zypper lr -u; zypper --non-interactive dup --dry-run | tail -30'
r sh -c 'zypper --non-interactive install --help | head -60; zypper --non-interactive dup --help | head -60'

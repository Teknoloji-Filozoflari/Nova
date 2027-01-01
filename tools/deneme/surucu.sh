h() { echo; echo "##### $*"; }
r() { h "$@"; "$@" >/tmp/o 2>&1; c=$?; tail -${N:-25} /tmp/o; echo "=> $c"; }
. /etc/os-release; echo "$PRETTY_NAME"; uname -r
units() { r sh -c 'ls /usr/lib/systemd/system | grep -i "cups\|ipp-usb\|avahi\|nvidia\|akmods"; for u in cups.socket cups.service cups.path avahi-daemon.service avahi-daemon.socket ipp-usb.service; do echo "$u $(systemctl is-enabled $u 2>&1)"; done; grep "^hosts" /etc/nsswitch.conf /usr/etc/nsswitch.conf; getent group lpadmin lp; command -v cupsd system-config-printer'; }
case "$ID" in
debian|ubuntu)
  export DEBIAN_FRONTEND=noninteractive
  apt-get update >/dev/null 2>&1; apt-get install -y systemd >/dev/null 2>&1
  r apt-get install -y cups system-config-printer ipp-usb; units
  N=60 r sh -c 'cat /etc/apt/sources.list.d/*.sources /etc/apt/sources.list; ls /usr/share/keyrings'
  if [ "$ID" = ubuntu ]; then
    N=40 r sh -c 'apt-get install -s ubuntu-restricted-addons | grep ^Inst'
    r sh -c 'apt-cache depends ubuntu-restricted-addons'
    r apt-get install -y ubuntu-restricted-addons
    r apt-get install -y ubuntu-drivers-common
    r ubuntu-drivers list; r ubuntu-drivers install; r ubuntu-drivers --help
    r sh -c 'apt-cache search "^nvidia-driver-[0-9]*(-open)?$"'
  else
    r apt-get install -y libavcodec-extra gstreamer1.0-libav gstreamer1.0-plugins-ugly gstreamer1.0-plugins-bad
    printf 'Types: deb\nURIs: http://deb.debian.org/debian\nSuites: trixie\nComponents: contrib non-free\nSigned-By: /usr/share/keyrings/debian-archive-keyring.gpg\n' > /etc/apt/sources.list.d/nova-nonfree.sources
    r apt-get update
    r sh -c 'apt-get install -s nvidia-driver linux-headers-amd64 | grep "^Inst nvidia\|^Inst linux\|^Inst firmw"'
    r apt-get install -y nvidia-driver linux-headers-amd64 firmware-misc-nonfree
    r sh -c 'dkms status; cat /etc/modprobe.d/*nvidia* | head -20; ls /etc/modprobe.d'
    r sh -c 'apt-get purge -y nvidia-driver "^nvidia-.*" && apt-get autoremove -y; dpkg -l | grep -i nvidia'
  fi
  r sh -c "dpkg-query -W -f '\${db:Status-Abbrev}\n' gstreamer1.0-libav libavcodec-extra" ;;
fedora)
  dnf -y install systemd >/dev/null 2>&1
  r dnf install -y cups system-config-printer ipp-usb; units
  r sh -c 'rpm -q ffmpeg-free libavcodec-free; dnf install -y ffmpeg-free'
  r dnf install -y "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$VERSION_ID.noarch.rpm" "https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$VERSION_ID.noarch.rpm"
  r dnf swap -y ffmpeg-free ffmpeg --allowerasing
  r dnf install -y gstreamer1-plugin-libav gstreamer1-plugins-ugly gstreamer1-plugins-bad-freeworld
  r sh -c 'rpm -q ffmpeg ffmpeg-libs libavcodec-freeworld'
  r dnf swap -y ffmpeg ffmpeg-free --allowerasing
  r dnf swap -y ffmpeg-free ffmpeg --allowerasing
  r sh -c 'dnf list --showduplicates akmod-nvidia "akmod-nvidia-*xx"; rpm -qa kernel\*'
  r dnf install -y akmod-nvidia kernel kernel-devel
  r sh -c 'k=$(rpm -q --qf "%{VERSION}-%{RELEASE}.%{ARCH}\n" kernel | tail -1); akmods --force --kernels $k; ls /lib/modules/$k/extra/nvidia* ; akmods --help; cat /usr/lib/modprobe.d/*nvidia*; ls /etc/pki/akmods'
  r sh -c 'dnf remove -y akmod-nvidia "xorg-x11-drv-nvidia*"; rpm -qa | grep -i nvidia' ;;
arch)
  pacman -Syu --noconfirm >/dev/null 2>&1
  r pacman -S --needed --noconfirm cups system-config-printer ipp-usb avahi nss-mdns; units
  r pacman -S --needed --noconfirm ffmpeg gst-libav gst-plugins-ugly gst-plugins-bad
  for p in nvidia-open nvidia-open-lts nvidia-open-dkms nvidia-utils linux-lts; do N=4 r pacman -Si $p; done
  r pacman -S --needed --noconfirm linux nvidia-open
  r sh -c 'cat /usr/lib/modprobe.d/nvidia*; ls /usr/lib/modules; pacman -Q linux nvidia-open nvidia-utils'
  r pacman -Rns --noconfirm nvidia-open ;;
opensuse*)
  zypper -n refresh >/dev/null 2>&1; zypper -n install systemd >/dev/null 2>&1
  r zypper -n install cups system-config-printer ipp-usb avahi; units
  r zypper -n install opi
  r rpm -q --whatprovides libavcodec-full
  N=60 r opi -n codecs
  r zypper lr -u
  r rpm -q --whatprovides libavcodec-full
  r rpm -q --qf '%{NAME} %{VENDOR}\n' ffmpeg gstreamer-plugins-libav gstreamer-plugins-ugly-codecs gstreamer-plugins-bad-codecs
  n=$([ "$ID" = opensuse-tumbleweed ] && echo Tumbleweed || echo Leap)
  r zypper -n install openSUSE-repos-$n-NVIDIA
  r zypper -n --gpg-auto-import-keys refresh
  N=12 r zypper se 'nvidia*G07*'
  N=12 r zypper se 'nvidia*G06*'
  N=60 r zypper -n install nvidia-open-driver-G07-signed-kmp-meta nvidia-video-G07 nvidia-compute-utils-G07 nvidia-gl-G07
  N=60 r zypper -n install nvidia-open-driver-G06-signed-kmp-meta
  N=60 r zypper -n install nvidia-open-driver-G06-signed-kmp-default nvidia-video-G06 nvidia-compute-utils-G06 nvidia-gl-G06
  r sh -c 'rpm -qa | grep -i nvidia; rpm -q kernel-default' ;;
esac
exit 0

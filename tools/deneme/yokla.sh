h() { echo; echo "##### $*"; }
r() { h "$@"; "$@" >/tmp/o 2>&1; c=$?; tail -${N:-40} /tmp/o; echo "=> $c"; }
. /etc/os-release; echo "$PRETTY_NAME"; cat /etc/os-release
zypper --non-interactive refresh >/dev/null
N=12 r zypper --non-interactive install -y sudo openssh-server firewalld fail2ban restic util-linux-systemd os-update zram-generator
N=5 r zypper --non-interactive install -y zypper
N=200 r sh -c "grep -v '^#' /usr/etc/sudoers | grep ."; N=200 r sh -c "grep -v '^#' /etc/sudoers | grep ."
r ls -la /etc/sudoers.d /usr/etc/sudoers.d; r getent group wheel; r sh -c 'cat /etc/sudoers.d/* /usr/etc/sudoers.d/*'
r sh -c 'visudo -c'
r ls -la /etc/ssh /usr/etc/ssh /etc/ssh/sshd_config.d /usr/etc/ssh/sshd_config.d
r grep -rn -i 'include\|passwordauth\|permitroot\|usepam\|kbdinter' /etc/ssh /usr/etc/ssh
r rpm -ql os-update; N=200 r cat /usr/etc/os-update.conf; r sh -c 'cat /usr/lib/systemd/system/os-update.*'; N=250 r sh -c 'cat $(rpm -ql os-update | grep bin/)'
r rpm -ql zram-generator
r sh -c 'zypper --no-refresh se -s nvidia | grep -v " devel" | head -40'; r sh -c 'zypper --no-refresh se repos | head -20'
r sh -c 'zypper --no-refresh se -s pam | grep -i "google\|apparmor"'
r firewall-offline-cmd --list-all
r sh -c 'ls /etc/fail2ban /etc/fail2ban/jail.d; cat /etc/fail2ban/paths-opensuse.conf'
r sh -c 'cat /etc/pam.d/sshd /usr/lib/pam.d/sshd /etc/pam.d/common-auth /etc/pam.d/su'
r sh -c 'zypper --non-interactive rm --clean-deps -y fail2ban | tail -20'
r sh -c 'zypper --non-interactive install -y ncdu btop >/dev/null; rpm -e ncdu; zypper --no-refresh packages --unneeded'
r sh -c 'printf "\n" ; ls -la /var/lib/zypp; head -5 /var/lib/zypp/AutoInstalled'
r sh -c 'echo ncdu >> /var/lib/zypp/AutoInstalled; zypper --non-interactive install -y ncdu | tail -3; echo ncdu >> /var/lib/zypp/AutoInstalled; zypper --no-refresh packages --unneeded; zypper --no-refresh -x packages --unneeded'
r zypper addlock btop; r zypper -q locks; r sh -c 'zypper --no-refresh -q lu; zypper --no-refresh -q lu -a'
r sh -c 'command -v systemctl; ls /usr/lib/systemd/system/sshd* /usr/lib/systemd/system/*timer'
r sh -c 'zypper --non-interactive --gpg-auto-import-keys ar -f https://ftp.gwdg.de/pub/linux/misc/packman/suse/openSUSE_Tumbleweed/Essentials/ x; zypper lr -d; ls /etc/zypp/repos.d /usr/share/zypp/local/service 2>/dev/null'

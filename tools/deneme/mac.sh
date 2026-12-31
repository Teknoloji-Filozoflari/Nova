r() { echo; echo "##### $*"; "$@" 2>&1 | head -40; echo "=> ${PIPESTATUS[0]}"; }
r sw_vers; r fdesetup status; r tmutil destinationinfo; r tmutil latestbackup; r tmutil status; r defaults read /Library/Preferences/com.apple.TimeMachine
r plutil -p /Library/Preferences/com.apple.TimeMachine.plist; r ls -la /Library/Preferences/com.apple.TimeMachine.plist
r /usr/libexec/ApplicationFirewall/socketfilterfw --getglobalstate
r networksetup -listallnetworkservices; r networksetup -listnetworkserviceorder; r route -n get default; r scutil --dns; r scutil --nwi
for s in Ethernet Wi-Fi; do r networksetup -getdnsservers $s; done
r networksetup -setdnsservers Ethernet 1.1.1.1 1.0.0.1; r networksetup -getdnsservers Ethernet; r sudo networksetup -setdnsservers Ethernet Empty; r networksetup -getdnsservers Ethernet
r csrutil status; r spctl --status; r brew pin git; r brew list --pinned; r brew unpin git; r npm config get cache; r pip3 cache dir; r ls ~/.cargo/registry; r fdesetup isactive

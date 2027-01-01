# GEÇİCİ
(sudo apt-get update -qq && sudo apt-get install -y -qq docker.io || sudo dnf install -y -q moby-engine || sudo pacman -S --noconfirm docker || sudo zypper -n install docker) >/tmp/dk 2>&1
sudo systemctl start docker || tail -5 /tmp/dk
sudo docker --version; sudo python3 tools/deneme/alistir.py docker; sudo docker ps -a; sudo docker volume ls; sudo docker images

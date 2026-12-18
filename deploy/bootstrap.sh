#!/usr/bin/env bash
# One-time setup for a fresh Ubuntu 24.04 VM. Run as root.
set -euo pipefail

# 2 GB swap so the API build and the JVM fit in 1 GB of RAM.
if [ ! -f /swapfile ]; then
  fallocate -l 2G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
  echo '/swapfile none swap sw 0 0' >> /etc/fstab
  sysctl -w vm.swappiness=10 && echo 'vm.swappiness=10' > /etc/sysctl.d/99-swap.conf
fi

if ! command -v docker >/dev/null; then
  curl -fsSL https://get.docker.com | sh
fi

# Keep Docker logs from filling the disk.
cat > /etc/docker/daemon.json <<'JSON'
{ "log-driver": "json-file", "log-opts": { "max-size": "10m", "max-file": "3" } }
JSON
systemctl restart docker

# Security updates without manual work.
apt-get install -y unattended-upgrades

if [ ! -d /opt/kretea-trends ]; then
  git clone --depth 1 https://github.com/hlkcnplt/kretea-trends.git /opt/kretea-trends
fi

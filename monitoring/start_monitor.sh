#! /bin/bash
#   ip -br addr | grep 192.168.128.1
#   
#It should return something similar to:
#   br-xxxxxxxxxxxx UP 192.168.128.1/20
#
#Then add:
#   sudo ufw allow in on br-xxxxxxxxxxxx from 192.168.128.0/20

#sudo ufw allow from 192.168.128.0/20 to any port 9256 proto tcp

docker network create monitoring

docker compose -f ./grafana/docker-compose.yaml up -d
docker compose -f ./prometheus/docker-compose.yaml up -d
#! /bin/bash

docker compose -f ./grafana/docker-compose.yaml down  
docker compose -f ./prometheus/docker-compose.yaml down 
docker network rm monitoring
